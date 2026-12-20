use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use crate::row::{Kind, Row};
use crate::value;

#[derive(Clone, Debug)]
pub enum Told {
    Value(String, Result<String, String>),
    Done(String, Result<(), String>),
}

enum Ask {
    Look(String),
    Set(usize, String),
    Press(usize),
}

#[derive(Default)]
struct Turn {
    waiting: u32,
    changes: u64,
    reading: bool,
    again: bool,
}

type Turns = Mutex<HashMap<usize, Turn>>;

struct Inner {
    rows: Vec<Row>,
    turns: Turns,
    tell: Box<dyn Fn(Told) + Send + Sync>,
}

#[derive(Clone)]
pub struct Model {
    inner: Arc<Inner>,
    looks: Sender<Ask>,
    changes: Sender<Ask>,
}

fn locked(turns: &Turns) -> MutexGuard<'_, HashMap<usize, Turn>> {
    turns.lock().unwrap_or_else(PoisonError::into_inner)
}

fn valued(row: &Row) -> bool {
    !matches!(row.kind, Kind::Button | Kind::Note)
}

impl Inner {
    fn read(self: &Arc<Inner>, at: usize) {
        {
            let mut turns = locked(&self.turns);
            let turn = turns.entry(at).or_default();
            if turn.reading {
                turn.again = true;
                return;
            }
            turn.reading = true;
        }
        let inner = self.clone();
        thread::spawn(move || while inner.read_once(at) {});
    }

    fn read_once(&self, at: usize) -> bool {
        let before = {
            let mut turns = locked(&self.turns);
            let turn = turns.entry(at).or_default();
            turn.again = false;
            turn.changes
        };
        let row = &self.rows[at];
        let value = value::value(row);
        let mut turns = locked(&self.turns);
        let turn = turns.entry(at).or_default();
        let fresh = turn.waiting == 0 && turn.changes == before;
        let again = turn.again;
        turn.reading = again;
        drop(turns);
        if fresh {
            (self.tell)(Told::Value(row.name.clone(), value));
        }
        again
    }

    fn look(self: &Arc<Inner>, page: &str) {
        for (at, row) in self.rows.iter().enumerate() {
            if row.page == page && valued(row) {
                self.read(at);
            }
        }
    }

    fn change(self: &Arc<Inner>, at: usize, work: impl FnOnce(&Row) -> Result<(), String>) {
        let row = &self.rows[at];
        let done = work(row);
        {
            let mut turns = locked(&self.turns);
            let turn = turns.entry(at).or_default();
            turn.waiting = turn.waiting.saturating_sub(1);
            turn.changes += 1;
        }
        (self.tell)(Told::Done(row.name.clone(), done));
        self.look(&row.page);
    }
}

fn worker(
    inner: &Arc<Inner>,
    name: &str,
    work: impl Fn(&Arc<Inner>, Ask) + Send + 'static,
) -> Sender<Ask> {
    let (send, receive) = mpsc::channel();
    let inner = inner.clone();
    let _ = thread::Builder::new()
        .name(name.to_string())
        .spawn(move || {
            for ask in receive {
                work(&inner, ask);
            }
        });
    send
}

fn answer(inner: &Arc<Inner>, ask: Ask) {
    match ask {
        Ask::Look(page) => inner.look(&page),
        Ask::Set(at, value) => inner.change(at, |row| value::set(row, &value)),
        Ask::Press(at) => inner.change(at, value::press),
    }
}

impl Model {
    pub fn start(rows: Vec<Row>, tell: impl Fn(Told) + Send + Sync + 'static) -> Model {
        let inner = Arc::new(Inner {
            rows,
            turns: Turns::default(),
            tell: Box::new(tell),
        });
        Model {
            looks: worker(&inner, "looks", answer),
            changes: worker(&inner, "changes", answer),
            inner,
        }
    }

    pub fn rows(&self) -> &[Row] {
        &self.inner.rows
    }

    pub fn look(&self, page: &str) {
        let _ = self.looks.send(Ask::Look(page.to_string()));
    }

    fn at(&self, name: &str) -> Option<usize> {
        self.inner.rows.iter().position(|row| row.name == name)
    }

    pub fn busy(&self, name: &str) -> bool {
        let turns = locked(&self.inner.turns);
        self.at(name)
            .and_then(|at| turns.get(&at))
            .is_some_and(|turn| turn.waiting > 0)
    }

    pub fn working(&self) -> bool {
        let turns = locked(&self.inner.turns);
        turns.values().any(|turn| turn.waiting > 0)
    }

    fn change(&self, name: &str, ask: impl FnOnce(usize) -> Ask) {
        let Some(at) = self.at(name) else {
            return;
        };
        locked(&self.inner.turns).entry(at).or_default().waiting += 1;
        let _ = self.changes.send(ask(at));
    }

    pub fn set(&self, name: &str, value: &str) {
        self.change(name, |at| Ask::Set(at, value.to_string()));
    }

    pub fn press(&self, name: &str) {
        self.change(name, Ask::Press);
    }
}
