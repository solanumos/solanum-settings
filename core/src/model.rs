use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use solanum_common::events::Event;

use crate::check::condition;
use crate::job::{Code, Key, Talk};
use crate::list::{Item, List};
use crate::load::{Part, Settings};
use crate::pages::{check, home, phone};
use crate::question::Question;
use crate::row::{Choice, Keep, Row, Whose};
use crate::{act, value};

const SECOND: Duration = Duration::from_secs(1);

#[derive(Clone, Debug)]
pub enum Told {
    Options(String, Vec<Choice>),
    Value(String, Result<String, String>),
    Items(String, Result<Vec<Item>, String>),
    Inside(String, String, Result<Vec<Item>, String>),
    Said(Key, Event),
    Asked(Key, Question),
    Shown(Code),
    Done(Key, Result<(), String>),
}

enum Ask {
    Look(String),
    Opened(String),
    Change(usize, Option<String>),
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Read {
    Row(usize),
    List(usize),
    Inside(usize, String),
}

#[derive(Default)]
struct Turn {
    waiting: u32,
    changes: u64,
    reading: bool,
    again: bool,
}

struct Job {
    stop: Arc<AtomicBool>,
    answers: Sender<Option<String>>,
    next: Option<String>,
}

#[derive(Default)]
struct Page {
    shown: Mutex<Option<String>>,
    changed: Condvar,
}

struct Inner {
    settings: Settings,
    turns: Mutex<HashMap<Read, Turn>>,
    jobs: Mutex<HashMap<Key, Job>>,
    open: Mutex<HashSet<(usize, String)>>,
    page: Page,
    tell: Box<dyn Fn(Told) + Send + Sync>,
}

#[derive(Clone)]
pub struct Model {
    inner: Arc<Inner>,
    looks: Sender<Ask>,
    changes: Sender<Ask>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Inner {
    fn read(self: &Arc<Inner>, what: Read) {
        {
            let mut turns = locked(&self.turns);
            let turn = turns.entry(what.clone()).or_default();
            if turn.reading {
                turn.again = true;
                return;
            }
            turn.reading = true;
        }
        let inner = self.clone();
        thread::spawn(move || while inner.read_once(&what) {});
    }

    fn options(&self, row: &Row) {
        if matches!(row.keep(), Keep::Own(own) if own.choices.is_some()) {
            (self.tell)(Told::Options(row.name.clone(), row.options()));
        }
    }

    fn found(&self, what: &Read) -> Told {
        match what {
            Read::Row(at) => {
                let row = &self.settings.rows[*at];
                self.options(row);
                Told::Value(row.name.clone(), value::value(row))
            }
            Read::List(at) => {
                let list = &self.settings.lists[*at];
                Told::Items(list.name.clone(), act::seen(list))
            }
            Read::Inside(at, item) => {
                let list = &self.settings.lists[*at];
                Told::Inside(list.name.clone(), item.clone(), act::inside(list, item))
            }
        }
    }

    fn read_once(&self, what: &Read) -> bool {
        let before = {
            let mut turns = locked(&self.turns);
            let turn = turns.entry(what.clone()).or_default();
            turn.again = false;
            turn.changes
        };
        let told = self.found(what);
        let mut turns = locked(&self.turns);
        let turn = turns.entry(what.clone()).or_default();
        let fresh = turn.waiting == 0 && turn.changes == before;
        let again = turn.again;
        turn.reading = again;
        drop(turns);
        if fresh {
            (self.tell)(told);
        }
        if let Read::List(at) = what {
            self.retell(*at);
        }
        again
    }

    fn retell(&self, at: usize) {
        if self.settings.lists[at].name != check::LIST {
            return;
        }
        let open = locked(&self.open).clone();
        for (_, item) in open.into_iter().filter(|(list, _)| *list == at) {
            (self.tell)(self.found(&Read::Inside(at, item)));
        }
    }

    fn look(self: &Arc<Inner>, page: &str) {
        let parts = self.settings.parts(page);
        let when = parts.iter().flat_map(Part::when);
        let named = when.filter_map(|when| condition(when));
        let named: HashSet<&str> = named.map(|(name, _, _)| name).collect();
        for (at, row) in self.settings.rows.iter().enumerate() {
            let read = row.page == page || named.contains(row.name.as_str());
            if read && row.valued() && !row.terminal {
                self.read(Read::Row(at));
            }
        }
        for (at, list) in self.settings.lists.iter().enumerate() {
            if list.page == page {
                self.read(Read::List(at));
            }
        }
        let open = locked(&self.open).clone();
        for (at, item) in open {
            let list = &self.settings.lists[at];
            if list.page == page && list.name != check::LIST {
                self.read(Read::Inside(at, item));
            }
        }
    }

    fn change(self: &Arc<Inner>, at: usize, work: impl FnOnce(&Row) -> Result<(), String>) {
        let row = &self.settings.rows[at];
        let done = work(row);
        {
            let mut turns = locked(&self.turns);
            let turn = turns.entry(Read::Row(at)).or_default();
            turn.waiting = turn.waiting.saturating_sub(1);
            turn.changes += 1;
        }
        (self.tell)(Told::Done(Key::Row(row.name.clone()), done));
        self.look(&row.page);
    }

    fn run(
        self: &Arc<Inner>,
        key: Key,
        page: &str,
        work: impl FnOnce(&Talk) -> Result<(), String> + Send + 'static,
    ) {
        let (answers, given) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let job = Job {
            stop: stop.clone(),
            answers,
            next: None,
        };
        {
            let mut jobs = locked(&self.jobs);
            if jobs.contains_key(&key) {
                return;
            }
            jobs.insert(key.clone(), job);
        }
        let (inner, page) = (self.clone(), page.to_string());
        thread::spawn(move || {
            let done = work(&Talk {
                say: &|event| (inner.tell)(Told::Said(key.clone(), event)),
                show: &|code| (inner.tell)(Told::Shown(code)),
                ask: &|question| {
                    (inner.tell)(Told::Asked(key.clone(), question.clone()));
                    given.recv().ok().flatten()
                },
                stopped: &|| stop.load(Ordering::SeqCst),
            });
            locked(&inner.jobs).remove(&key);
            (inner.tell)(Told::Done(key, done));
            inner.look(&page);
        });
    }

    fn next(&self, key: &Key) -> Option<String> {
        locked(&self.jobs).get_mut(key)?.next.take()
    }

    fn follow(self: &Arc<Inner>) {
        let mut passed = 0u64;
        loop {
            let mut shown = locked(&self.page.shown);
            while shown.is_none() {
                let waited = self.page.changed.wait(shown);
                shown = waited.unwrap_or_else(PoisonError::into_inner);
            }
            let page = shown.clone();
            drop(shown);
            thread::sleep(SECOND);
            passed += 1;
            for (at, list) in self.settings.lists.iter().enumerate() {
                let due = list.every > 0 && passed % list.every == 0;
                if due && Some(&list.page) == page.as_ref() {
                    self.read(Read::List(at));
                }
            }
        }
    }
}

fn named(name: &str, work: impl FnOnce() + Send + 'static) {
    let _ = thread::Builder::new().name(name.to_string()).spawn(work);
}

fn worker(inner: &Arc<Inner>, name: &str) -> Sender<Ask> {
    let (send, receive) = mpsc::channel();
    let inner = inner.clone();
    named(name, move || {
        for ask in receive {
            match ask {
                Ask::Look(page) => inner.look(&page),
                Ask::Opened(page) => {
                    home::opened(&page);
                    phone::opened(&page);
                }
                Ask::Change(at, Some(value)) => inner.change(at, |row| value::set(row, &value)),
                Ask::Change(at, None) => inner.change(at, value::press),
            }
        }
    });
    send
}

impl Model {
    pub fn start(settings: Settings, tell: impl Fn(Told) + Send + Sync + 'static) -> Model {
        let inner = Arc::new(Inner {
            settings,
            turns: Mutex::default(),
            jobs: Mutex::default(),
            open: Mutex::default(),
            page: Page::default(),
            tell: Box::new(tell),
        });
        let following = inner.clone();
        named("pages", move || following.follow());
        Model {
            looks: worker(&inner, "looks"),
            changes: worker(&inner, "changes"),
            inner,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.inner.settings
    }

    pub fn read(&self, page: &str) {
        let _ = self.looks.send(Ask::Look(page.to_string()));
    }

    pub fn look(&self, page: &str) {
        let before = locked(&self.inner.page.shown).replace(page.to_string());
        self.inner.page.changed.notify_all();
        if before.as_deref() != Some(page) {
            self.read(page);
        }
    }

    pub fn opened(&self, page: &str) {
        let _ = self.looks.send(Ask::Opened(page.to_string()));
        self.look(page);
    }

    pub fn rest(&self) {
        locked(&self.inner.page.shown).take();
    }

    fn at(&self, name: &str) -> Option<usize> {
        let rows = &self.inner.settings.rows;
        rows.iter().position(|row| row.name == name)
    }

    pub fn list(&self, name: &str) -> Option<&List> {
        let lists = &self.inner.settings.lists;
        lists.iter().find(|list| list.name == name)
    }

    fn place(&self, name: &str, item: &str) -> Option<(usize, String)> {
        let lists = &self.inner.settings.lists;
        let at = lists.iter().position(|list| list.name == name)?;
        Some((at, item.to_string()))
    }

    pub fn enter(&self, list: &str, item: &str) {
        if let Some((at, item)) = self.place(list, item) {
            locked(&self.inner.open).insert((at, item.clone()));
            self.inner.read(Read::Inside(at, item));
        }
    }

    pub fn leave(&self, list: &str, item: &str) {
        if let Some(place) = self.place(list, item) {
            locked(&self.inner.open).remove(&place);
        }
    }

    pub fn busy(&self, key: &Key) -> bool {
        if locked(&self.inner.jobs).contains_key(key) {
            return true;
        }
        let Key::Row(name) = key else {
            return false;
        };
        let turns = locked(&self.inner.turns);
        self.at(name)
            .and_then(|at| turns.get(&Read::Row(at)))
            .is_some_and(|turn| turn.waiting > 0)
    }

    pub fn working(&self) -> bool {
        let waiting = |turn: &Turn| turn.waiting > 0;
        !locked(&self.inner.jobs).is_empty() || locked(&self.inner.turns).values().any(waiting)
    }

    pub fn asks_first(&self, row: &Row) -> bool {
        row.events || row.whose == Whose::Computer
    }

    pub fn change(&self, name: &str, value: Option<&str>) {
        let Some(at) = self.at(name) else {
            return;
        };
        let value = value.map(str::to_string);
        let row = &self.inner.settings.rows[at];
        if self.asks_first(row) {
            let (key, changed) = (Key::Row(name.to_string()), row.clone());
            if let Some(job) = locked(&self.inner.jobs).get_mut(&key) {
                job.next = value;
                return;
            }
            let (inner, own) = (self.inner.clone(), key.clone());
            self.inner.run(key, &row.page, move |talk| {
                let mut done = value::change(&changed, value.as_deref(), talk);
                while let Some(next) = inner.next(&own).filter(|_| !(talk.stopped)()) {
                    done = value::change(&changed, Some(&next), talk);
                }
                done
            });
            return;
        }
        let mut turns = locked(&self.inner.turns);
        turns.entry(Read::Row(at)).or_default().waiting += 1;
        drop(turns);
        let _ = self.changes.send(Ask::Change(at, value));
    }

    pub fn act(&self, key: &Key, action: &str, text: &str) {
        let (Key::Item(list, item) | Key::Inside(list, item, _)) = key else {
            return;
        };
        let Some(list) = self.list(list) else {
            return;
        };
        let (own, item) = (list.clone(), item.to_string());
        let (action, text) = (action.to_string(), text.to_string());
        self.inner.run(key.clone(), &list.page, move |talk| {
            act::act(&own, &item, &action, &text, talk)
        });
    }

    pub fn answer(&self, key: &Key, answer: Option<String>) {
        if let Some(job) = locked(&self.inner.jobs).get(key) {
            let _ = job.answers.send(answer);
        }
    }

    pub fn stop(&self, key: &Key) {
        if let Some(job) = locked(&self.inner.jobs).get(key) {
            job.stop.store(true, Ordering::SeqCst);
            let _ = job.answers.send(None);
        }
    }
}
