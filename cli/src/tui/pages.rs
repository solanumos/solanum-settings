use std::time::{Duration, Instant};

use settings_core::arrange::Order;
use settings_core::browse::Found;
use settings_core::job::{self, Code, Key};
use settings_core::keys;
use settings_core::list::{Action, Item};
use settings_core::model::{Model, Told};
use settings_core::pages::{self, Page};
use settings_core::question::{Asks, Question};
use settings_core::row::{Kind, Row};
use settings_core::sent::Sent;
use settings_core::{Part, desktop};
use solanum_common::log;
use solanum_common::status::Status;
use solanum_common::words::t;

use super::arrange::Arrange;
use super::dialog::{Body, Dialog};
use super::entry::{self, Spot};
use super::held::Held;
use super::list::List;
use super::text::pad;

const NOTICED: Duration = Duration::from_secs(12);
const SETTLES: Duration = Duration::from_millis(250);
const PASSING: Duration = Duration::from_millis(150);
const HOLDS: Duration = Duration::from_secs(2);
const KEYS: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Rows,
    Search,
    Pages,
}

pub enum Then {
    Nothing,
    Leave,
    Answer(Key),
    Act(Key, Box<Action>),
    Set(Key),
    More(Key, Vec<Action>),
}

pub enum Over {
    Dialog(Box<Dialog>, Then),
    Arrange(Box<Arrange>, Key),
    Code(Code),
}

pub struct Notice {
    pub status: Option<Status>,
    pub text: String,
    until: Instant,
}

struct Soon {
    key: Key,
    value: String,
    at: Instant,
}

pub struct Pages {
    pub held: Held,
    pub pages: Vec<Page>,
    pub page: usize,
    pub top: usize,
    pub list: List,
    pub zone: Zone,
    pub typed: String,
    pub over: Vec<Over>,
    pub notice: Option<Notice>,
    pub left: bool,
    pub sent: Sent,
    aim: Option<Key>,
    soon: Option<Soon>,
    passing: Option<Instant>,
    pub began: Instant,
    pub enters: Option<Instant>,
}

impl Pages {
    pub fn new(model: Model) -> Pages {
        let settings = model.settings();
        let pages = pages::all().filter(|page| settings.shows(page.id));
        let pages: Vec<Page> = pages.collect();
        Pages {
            held: Held::new(model),
            pages,
            page: 0,
            top: 0,
            list: List::default(),
            zone: Zone::Rows,
            typed: String::new(),
            over: Vec::new(),
            notice: None,
            left: false,
            sent: Sent::default(),
            aim: None,
            soon: None,
            passing: None,
            began: Instant::now(),
            enters: None,
        }
    }

    pub fn go(&mut self, page: &str, row: Option<&str>) {
        let settings = self.held.model.settings();
        let part = row.and_then(|row| settings.named(page, row));
        let key = part.map(|part| match part {
            Part::Row(row) => Key::Row(row.name.clone()),
            Part::List(list) => Key::Item(list.name.clone(), String::new()),
        });
        let page = key
            .as_ref()
            .map_or(page.to_string(), |key| self.held.page(key));
        self.zone = Zone::Rows;
        self.typed.clear();
        if let Some(at) = self.pages.iter().position(|each| each.id == page) {
            self.turn(at);
        }
        self.aim = key;
    }

    pub fn pass(&mut self, at: usize) {
        let Some(page) = self.pages.get(at) else {
            return;
        };
        let id = page.id;
        self.flush();
        self.page = at;
        self.typed.clear();
        self.sent = Sent::default();
        self.aim = None;
        self.list.start();
        self.held.calm(id);
        self.began = Instant::now();
        self.passing = Some(self.began + PASSING);
    }

    pub fn turn(&mut self, at: usize) {
        self.pass(at);
        self.stay();
    }

    fn stay(&mut self) {
        let page = self.pages.get(self.page).map(|page| page.id);
        if let (Some(_), Some(page)) = (self.passing.take(), page) {
            self.held.opened(page);
        }
    }

    pub fn find(&mut self, typed: String) {
        self.typed = typed;
        self.aim = None;
        self.began = Instant::now();
        self.list.start();
        self.held.search(self.typed.trim());
    }

    pub fn searching(&self) -> bool {
        !self.typed.trim().is_empty()
    }

    fn lend(&mut self, late: bool) {
        let lent = self.held.lent.take();
        let chosen = |list: &String| {
            let head = Spot::At(Key::Item(list.clone(), String::new()));
            self.list.spot == Some(head)
        };
        self.held.lent = match &self.aim {
            Some(Key::Item(list, _)) if late => Some(list.clone()),
            _ => lent.filter(chosen),
        };
    }

    pub fn fill(&mut self) {
        let late = self.began.elapsed() >= HOLDS;
        self.lend(late);
        let typed = self.typed.trim();
        let lines = match typed.is_empty() {
            true => {
                let page = self.pages.get(self.page).copied();
                page.map_or(Vec::new(), |page| entry::lines(&self.held, page, ""))
            }
            false => {
                let pages = self.pages.iter().copied();
                let found = pages.flat_map(|page| entry::lines(&self.held, page, typed));
                found.collect()
            }
        };
        self.list.fill(lines, self.aim.is_some(), late);
        self.aimed();
        if late && matches!(self.aim, Some(Key::Item(..))) {
            self.aim = None;
            self.list.land();
        }
    }

    fn aimed(&mut self) {
        let Some(key) = &self.aim else {
            return;
        };
        let spot = Spot::At(key.clone());
        let whole = match key {
            Key::Item(list, _) if self.held.items.contains_key(list) => self.list.first_of(list),
            _ => None,
        };
        let found = if self.list.has(&spot) {
            Some(spot)
        } else {
            whole
        };
        if found.is_some() {
            self.aim = None;
            self.list.reach(found);
        }
    }

    pub fn moved(&mut self) {
        self.aim = None;
    }

    pub fn say(&mut self, status: Option<Status>, text: &str) {
        self.notice = Some(Notice {
            status,
            text: text.to_string(),
            until: Instant::now() + NOTICED,
        });
    }

    pub fn told(&mut self, told: Told) {
        match told {
            Told::Asked(key, mut question) => {
                for line in self.held.above(&key) {
                    question.text = format!("{}\n{line}", question.text);
                }
                let dialog = Dialog::of(&question, &t("Go on", &[]));
                let below = self.over.len().saturating_sub(1);
                let asked = Over::Dialog(Box::new(dialog), Then::Answer(key));
                self.over.insert(below, asked);
                if self.over.len() == 1 {
                    self.wary();
                }
            }
            Told::Shown(code) => self.over.push(Over::Code(code)),
            Told::Done(key, done) => {
                let own = |over: &Over| match over {
                    Over::Dialog(_, Then::Answer(asked)) => *asked == key,
                    _ => false,
                };
                self.over.retain(|over| !own(over));
                self.sent.done(&key, &done);
                self.ended(&key, &done);
                self.held.told(Told::Done(key, done), None);
            }
            told => {
                let keeps = self.soon.as_ref().map(|soon| &soon.key);
                self.held.told(told, keeps);
            }
        }
    }

    fn ended(&mut self, key: &Key, done: &Result<(), String>) {
        let mut why = self.held.missed(key);
        if let Err(error) = done {
            log::warn(format_args!("{key:?}: {error}"));
            let seen = [Spot::At(key.clone()), Spot::Run(key.clone())];
            if !seen.iter().any(|spot| self.list.seen.contains(spot)) {
                why.clone_from(error);
            }
        }
        if !why.is_empty() {
            let label = self.held.label(key);
            self.say(Some(Status::Fail), &format!("{label}: {why}"));
        }
    }

    pub fn found(&mut self, found: Found) {
        if let Some(Over::Dialog(dialog, _)) = self.over.last_mut() {
            if let Body::Field(entered) = &mut dialog.body {
                entered.found = Some(found);
            }
        }
    }

    pub fn looks(&self) -> Option<(Question, String)> {
        let Some(Over::Dialog(dialog, _)) = self.over.last() else {
            return None;
        };
        let Body::Field(entered) = &dialog.body else {
            return None;
        };
        Some((entered.question.clone(), entered.looks()?))
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        if self
            .notice
            .as_ref()
            .is_some_and(|notice| notice.until <= now)
        {
            self.notice = None;
        }
        if self.passing.is_some_and(|until| until <= now) {
            self.stay();
        }
        let due = self.soon.as_ref().filter(|soon| soon.at <= now);
        if let Some(waits) = due.map(|soon| self.blocked(&soon.key)) {
            match self.soon.as_mut().filter(|_| waits) {
                Some(soon) => soon.at = now + SETTLES,
                None => self.flush(),
            }
        }
        self.held.tick();
    }

    pub fn patience(&self) -> Option<Duration> {
        let notice = self.notice.as_ref().map(|notice| notice.until);
        let soon = self.soon.as_ref().map(|soon| soon.at);
        let holds = !matches!(self.aim, Some(Key::Row(_))) && self.list.holds();
        let holds = holds.then(|| self.began + HOLDS);
        let next = [notice, soon, holds, self.passing, self.held.next()];
        let next = next.into_iter().flatten().min();
        next.map(|next| next.saturating_duration_since(Instant::now()))
    }

    fn blocked(&self, key: &Key) -> bool {
        let model = &self.held.model;
        let asks = match key {
            Key::Row(name) => self.held.row(name).is_some_and(|row| model.asks_first(row)),
            _ => true,
        };
        asks && model.busy(key)
    }

    pub fn flush(&mut self) {
        if let Some(soon) = self.soon.take() {
            self.set(&soon.key, &soon.value);
        }
    }

    pub fn set_soon(&mut self, key: &Key, value: &str) {
        if self.soon.as_ref().is_some_and(|soon| soon.key != *key) {
            self.flush();
        }
        self.held.hold(key, value);
        self.soon = Some(Soon {
            key: key.clone(),
            value: value.to_string(),
            at: Instant::now() + SETTLES,
        });
    }

    fn starts(&mut self, key: &Key, steps: bool) {
        self.notice = None;
        self.held.starts(key, steps);
        if steps {
            self.fill();
            self.list.reach(Some(Spot::Run(key.clone())));
        }
    }

    pub fn set(&mut self, key: &Key, value: &str) {
        let Key::Row(name) = key else {
            let action = Action::new(key.sets(), "");
            if !self.blocked(key) {
                self.held.hold(key, value);
                self.act(key, &action, value);
            }
            return;
        };
        let Some(row) = self.held.row(name).cloned() else {
            return;
        };
        self.change(&row, Some(value));
    }

    pub fn change(&mut self, row: &Row, value: Option<&str>) {
        let key = Key::Row(row.name.clone());
        if self.blocked(&key) {
            return;
        }
        if let Some(value) = value {
            self.held.hold(&key, value);
        }
        self.starts(&key, row.events);
        self.held.model.change(&row.name, value);
    }

    pub fn act(&mut self, key: &Key, action: &Action, text: &str) {
        if self.held.model.busy(key) {
            return;
        }
        self.starts(key, action.steps);
        self.held.model.act(key, &action.name, text);
    }

    pub fn chosen(&mut self, key: &Key, action: Action) {
        if let Some((page, row)) = &action.goes {
            return self.go(page, Some(row));
        }
        if action.inside {
            if let Key::Item(list, id) = key {
                let open = self.held.open.contains(&(list.clone(), id.clone()));
                self.held.turn(list, id, !open);
            }
            return;
        }
        match &action.asks {
            None => self.act(key, &action, ""),
            Some(question) => {
                let dialog = self.again(key, &action.name, question, &action.label);
                self.ask(dialog, Then::Act(key.clone(), Box::new(action)));
            }
        }
    }

    fn again(&self, key: &Key, action: &str, question: &Question, verb: &str) -> Dialog {
        let Some((typed, why)) = self.sent.refused(key, action) else {
            return Dialog::of(question, verb);
        };
        let mut dialog = Dialog::of(&question.again(typed), verb);
        dialog.refuse(why);
        dialog
    }

    pub fn ask(&mut self, dialog: Dialog, then: Then) {
        self.over.push(Over::Dialog(Box::new(dialog), then));
    }

    pub fn more(&mut self, key: &Key) {
        let Some(item) = self.held.item(key).filter(Item::has_more) else {
            return;
        };
        let first = usize::from(item.whole.is_empty());
        let actions: Vec<Action> = item.actions.into_iter().skip(first).collect();
        let labels = actions.iter().enumerate();
        let labels = labels.map(|(at, action)| (at.to_string(), action.label.clone()));
        let dialog = Dialog::menu(&item.label, &item.whole, labels.collect());
        self.ask(
            dialog.or(Action::left(&actions)),
            Then::More(key.clone(), actions),
        );
    }

    pub fn pick(&mut self, key: &Key) {
        let value = self.held.value(key).unwrap_or_default();
        let label = self.held.label(key);
        let dialog = Dialog::menu(&label, "", self.held.options(key));
        let dialog = dialog.helped(&self.held.help(key)).starts(&value);
        self.ask(dialog, Then::Set(key.clone()));
    }

    pub fn edit(&mut self, key: &Key, kind: Kind) {
        let value = self.held.value(key).unwrap_or_default();
        let help = match kind {
            Kind::Time => t("A time such as 21:30", &[]),
            _ => self.held.help(key),
        };
        let question = Asks::Text.question(&self.held.label(key), &[&value]);
        let dialog = self.again(key, "", &question, &t("Save", &[]));
        self.ask(dialog.helped(&help), Then::Set(key.clone()));
    }

    pub fn arrange(&mut self, row: &Row) {
        let key = Key::Row(row.name.clone());
        let value = self.held.value(&key).unwrap_or_default();
        let choices = self.held.options(&key);
        let names: Vec<&str> = choices.iter().map(|(name, _)| name.as_str()).collect();
        let order = Order::new(&value, row.lines.len(), &names);
        let lines = row.lines.iter().map(|line| t(line, &[])).collect();
        let arrange = Arrange::new(&t(&row.label, &[]), order, lines, choices);
        self.over.push(Over::Arrange(Box::new(arrange), key));
    }

    pub fn sheet(&mut self) {
        let line = |(keys, does): &keys::Hint| format!("{} {}", pad(keys, KEYS), t(does, &[]));
        let lines: Vec<String> = keys::in_terminal().iter().map(line).collect();
        let dialog = Dialog::menu(&t("Keys", &[]), &lines.join("\n"), Vec::new());
        self.ask(dialog.in_columns(), Then::Nothing);
    }

    pub fn close(&mut self) {
        self.flush();
        if self.held.running().is_empty() {
            self.left = true;
            return;
        }
        let (question, stop) = job::leaving();
        let dialog = Dialog::menu(&question, "", vec![(String::new(), stop)]);
        self.ask(dialog, Then::Leave);
    }

    pub fn stop(&mut self) {
        for key in self.held.running() {
            self.held.halt(&key);
        }
        self.left = true;
    }

    pub fn without(&mut self) {
        self.say(None, &desktop::words());
    }
}
