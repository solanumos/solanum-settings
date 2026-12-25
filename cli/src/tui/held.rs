use std::collections::{HashMap, HashSet};
use std::time::Instant;

use settings_core::job::{self, Key, READ, SLOW};
use settings_core::list::{Item, Look};
use settings_core::model::{Model, Told};
use settings_core::row::{Choice, Row};
use settings_core::said::Said;
use settings_core::search;
use settings_core::steps::{Steps, missed};
use settings_core::whys::Whys;
use settings_core::{NO, Part, YES, pages};
use solanum_common::events::Event;
use solanum_common::status::Status;
use solanum_common::words::t;

const ABOVE: usize = 6;

pub type Items = Result<Vec<Item>, String>;

pub struct Run {
    pub steps: Steps,
    pub running: bool,
    pub stopping: bool,
    pub said: Option<(Status, String)>,
    pub closes: Option<Instant>,
    missed: Vec<String>,
}

pub struct Held {
    pub model: Model,
    pub values: HashMap<String, Result<String, String>>,
    choices: HashMap<String, Vec<Choice>>,
    pub items: HashMap<String, Items>,
    pub inside: HashMap<(String, String), Items>,
    pub open: HashSet<(String, String)>,
    pub said: HashMap<Key, Said>,
    pub whys: Whys,
    pub runs: HashMap<Key, Run>,
    pub lent: Option<String>,
    pending: HashMap<Key, Instant>,
    asked: HashMap<&'static str, Instant>,
    ticked: Instant,
}

impl Held {
    pub fn new(model: Model) -> Held {
        Held {
            model,
            values: HashMap::new(),
            choices: HashMap::new(),
            items: HashMap::new(),
            inside: HashMap::new(),
            open: HashSet::new(),
            said: HashMap::new(),
            whys: Whys::default(),
            runs: HashMap::new(),
            lent: None,
            pending: HashMap::new(),
            asked: HashMap::new(),
            ticked: Instant::now(),
        }
    }

    pub fn row(&self, name: &str) -> Option<&Row> {
        let rows = &self.model.settings().rows;
        rows.iter().find(|row| row.name == name)
    }

    pub fn item(&self, key: &Key) -> Option<Item> {
        let same = |items: &Items, id: &String| {
            let items = items.as_ref().ok()?;
            items.iter().find(|item| item.id == *id).cloned()
        };
        match key {
            Key::Row(_) => None,
            Key::Item(list, id) if id.is_empty() => Some(self.model.list(list)?.head()),
            Key::Item(list, id) => {
                let open = self.open.contains(&(list.clone(), id.clone()));
                Some(same(self.items.get(list)?, id)?.dressed(open))
            }
            Key::Inside(list, item, _) if item.is_empty() => self.model.list(list)?.end(),
            Key::Inside(list, item, id) => {
                same(self.inside.get(&(list.clone(), item.clone()))?, id)
            }
        }
    }

    pub fn page(&self, key: &Key) -> String {
        match key {
            Key::Row(name) => self.row(name).map(|row| row.page.clone()),
            Key::Item(list, _) | Key::Inside(list, ..) => {
                self.model.list(list).map(|list| list.page.clone())
            }
        }
        .unwrap_or_default()
    }

    pub fn label(&self, key: &Key) -> String {
        match key {
            Key::Row(name) => self.row(name).map(|row| t(&row.label, &[])),
            _ => self.item(key).map(|item| item.label),
        }
        .unwrap_or_default()
    }

    pub fn help(&self, key: &Key) -> String {
        match key {
            Key::Row(name) => self.row(name).map(|row| t(&row.help, &[])),
            _ => self.item(key).map(|item| item.detail),
        }
        .unwrap_or_default()
    }

    pub fn value(&self, key: &Key) -> Option<String> {
        match key {
            Key::Row(name) => self.values.get(name)?.clone().ok(),
            _ => self.item(key).map(|item| item.value),
        }
    }

    pub fn options(&self, key: &Key) -> Vec<(String, String)> {
        if let Key::Row(name) = key {
            let live = self.choices.get(name);
            let own = self.row(name).map(|row| &row.choices);
            let choices = live.or(own).into_iter().flatten();
            let pair = |choice: &Choice| (choice.value.clone(), t(&choice.label, &[]));
            return choices.map(pair).collect();
        }
        let control = self.item(key).and_then(|item| item.control);
        control.map_or(Vec::new(), |control| control.choices)
    }

    pub fn hold(&mut self, key: &Key, value: &str) {
        let items = match key {
            Key::Row(name) => {
                self.values.insert(name.clone(), Ok(value.to_string()));
                return;
            }
            Key::Item(list, _) => self.items.get_mut(list),
            Key::Inside(list, item, _) => self.inside.get_mut(&(list.clone(), item.clone())),
        };
        let (Key::Item(_, id) | Key::Inside(_, _, id)) = key else {
            return;
        };
        let items = items.into_iter().flatten().flatten();
        for item in items.filter(|item| item.id == *id) {
            item.value = value.to_string();
        }
    }

    pub fn flipped(&self, key: &Key) -> Option<&'static str> {
        let value = self.value(key)?;
        Some(if value == YES { NO } else { YES })
    }

    pub fn told(&mut self, told: Told, keeps: Option<&Key>) {
        match told {
            Told::Options(name, choices) => {
                self.choices.insert(name, choices);
            }
            Told::Value(name, value) => {
                let key = Key::Row(name.clone());
                if !self.model.busy(&key) && keeps != Some(&key) {
                    self.whys.told(&name, value.as_ref().err());
                    self.values.insert(name, value);
                }
            }
            Told::Items(name, items) => {
                self.whys.told(&name, items.as_ref().err());
                self.fresh(&name, &items);
                self.items.insert(name, items);
            }
            Told::Inside(list, item, items) => {
                let place = (list, item);
                if self.open.contains(&place) {
                    self.inside.insert(place, items);
                }
            }
            Told::Said(key, event) => self.heard(key, &event),
            Told::Done(key, done) => self.done(key, &done),
            Told::Asked(..) | Told::Shown(_) => {}
        }
    }

    fn fresh(&mut self, name: &str, items: &Items) {
        let Ok(items) = items else {
            return;
        };
        let there = |id: &String| {
            let mut opens = items.iter().filter(|item| item.opens());
            opens.any(|item| item.id == *id)
        };
        let open = self.open.iter();
        let shut = open.filter(|(list, id)| list == name && !there(id));
        for (list, id) in shut.cloned().collect::<Vec<_>>() {
            self.turn(&list, &id, false);
        }
    }

    fn heard(&mut self, key: Key, event: &Event) {
        self.pending.remove(&key);
        match self.runs.get_mut(&key) {
            Some(run) => {
                if missed(event) && !run.stopping {
                    run.missed.push(event.text.clone());
                }
                run.steps.hear(event);
            }
            None => {
                let said = self.said.entry(key).or_default();
                said.wait(&job::doing(event));
            }
        }
    }

    fn answers(&self, key: &Key) -> bool {
        let Key::Item(name, id) = key else {
            return false;
        };
        let list = self.model.list(name).filter(|_| id.is_empty());
        list.is_some_and(|list| list.look == Look::Answer)
    }

    pub fn above(&self, key: &Key) -> Vec<String> {
        let Some(run) = self.runs.get(key) else {
            return Vec::new();
        };
        let warned = |(status, _): &&(Option<Status>, String)| *status == Some(Status::Warn);
        let warned = run.steps.steps.iter().rev().take_while(warned);
        let mut last: Vec<String> = warned.take(ABOVE).map(|(_, text)| text.clone()).collect();
        last.extend(run.steps.said.iter().rev().take(ABOVE).cloned());
        last.reverse();
        last
    }

    pub fn missed(&self, key: &Key) -> String {
        let run = self.runs.get(key).filter(|_| self.answers(key));
        let run = run.filter(|run| run.steps.told);
        run.map_or(String::new(), |run| run.missed.join("\n"))
    }

    fn done(&mut self, key: Key, done: &Result<(), String>) {
        self.pending.remove(&key);
        let valued = match &key {
            Key::Row(name) => self.row(name).is_some_and(Row::valued),
            _ => false,
        };
        let told = self.runs.get(&key).is_some_and(|run| run.steps.told);
        if told && self.answers(&key) {
            self.runs.remove(&key);
            return;
        }
        if let Some(run) = self.runs.get_mut(&key) {
            run.running = false;
            run.steps.end(done);
            run.said = Some(run.steps.outcome(done));
            run.closes = (valued && done.is_ok()).then(|| Instant::now() + READ);
            return;
        }
        let why = done.as_ref().err().map_or("", String::as_str);
        self.said.entry(key).or_default().end(why);
    }

    pub fn starts(&mut self, key: &Key, steps: bool) {
        if !steps {
            self.pending.insert(key.clone(), Instant::now() + SLOW);
            return;
        }
        let run = Run {
            steps: Steps::default(),
            running: true,
            stopping: false,
            said: None,
            closes: None,
            missed: Vec::new(),
        };
        self.runs.insert(key.clone(), run);
    }

    pub fn turn(&mut self, list: &str, id: &str, open: bool) {
        let place = (list.to_string(), id.to_string());
        self.inside.remove(&place);
        if open {
            self.open.insert(place);
            self.model.enter(list, id);
        } else {
            self.open.remove(&place);
            self.model.leave(list, id);
        }
    }

    pub fn close(&mut self, key: &Key) -> bool {
        let over = self.runs.get(key).is_some_and(|run| !run.running);
        if over {
            self.runs.remove(key);
        }
        over
    }

    pub fn halt(&mut self, key: &Key) {
        self.model.stop(key);
        if let Some(run) = self.runs.get_mut(key) {
            run.stopping = true;
        }
    }

    pub fn running(&self) -> Vec<Key> {
        let running = self.runs.iter().filter(|(_, run)| run.running);
        running.map(|(key, _)| key.clone()).collect()
    }

    pub fn calm(&mut self, page: &str) {
        let model = self.model.clone();
        let on = |name: &str| {
            let list = model.list(name).map(|list| list.page.as_str());
            list == Some(page)
        };
        let rows = &model.settings().rows;
        self.said.retain(|key, _| {
            let here = match key {
                Key::Row(name) => rows.iter().any(|row| row.name == *name && row.page == page),
                Key::Item(list, _) | Key::Inside(list, ..) => on(list),
            };
            here || model.busy(key)
        });
        let open = self.open.iter();
        let shut = open.filter(|(list, _)| !on(list));
        for (list, id) in shut.cloned().collect::<Vec<_>>() {
            self.turn(&list, &id, false);
        }
    }

    pub fn search(&mut self, typed: &str) {
        for page in pages::all() {
            if typed.is_empty() || self.asked.contains_key(page.id) {
                continue;
            }
            let parts = self.model.settings().parts(page.id);
            let words = search::words(&parts);
            if !parts.is_empty() && search::finds(typed, &t(page.label, &[]), &words) {
                self.model.read(page.id);
                self.asked.insert(page.id, Instant::now());
            }
        }
    }

    pub fn opened(&mut self, page: &'static str) {
        self.asked.entry(page).or_insert_with(Instant::now);
        self.model.opened(page);
    }

    pub fn slow(&self, page: &str) -> bool {
        let since = self.asked.get(page);
        since.is_some_and(|since| since.elapsed() >= SLOW)
    }

    pub fn reading(&self, page: &str) -> String {
        match self.slow(page) {
            true => t("Reading", &[]),
            false => String::new(),
        }
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        let slow = self.pending.iter().filter(|(_, at)| **at <= now);
        for key in slow.map(|(key, _)| key.clone()).collect::<Vec<_>>() {
            self.pending.remove(&key);
            if self.model.busy(&key) {
                let said = self.said.entry(key).or_default();
                said.wait(&t("Working", &[]));
            }
        }
        let kept = |run: &Run| run.closes.is_none_or(|at| at > now);
        self.runs.retain(|_, run| kept(run));
        self.ticked = now;
    }

    pub fn next(&self) -> Option<Instant> {
        let closes = self.runs.values().filter_map(|run| run.closes);
        let slow = self.asked.values().map(|since| *since + SLOW);
        let slow = slow.filter(|at| *at > self.ticked);
        closes
            .chain(self.pending.values().copied())
            .chain(slow)
            .min()
    }

    pub fn shows(&self, part: &Part) -> bool {
        let value = |name: &str| self.values.get(name)?.clone().ok();
        let known = |name: &str| self.model.settings().known(name, value);
        match part {
            Part::Row(row) => !row.terminal && row.fitting(known) && self.led(row),
            Part::List(list) if !list.fitting(known) => false,
            Part::List(list) => match self.items.get(&list.name) {
                Some(items) => list.heads(items),
                None => !list.hide,
            },
        }
    }

    fn led(&self, row: &Row) -> bool {
        let list = self.model.list(&row.after);
        list.is_none_or(|list| match self.items.get(&list.name) {
            Some(items) => list.leads(items),
            None => !list.hide,
        })
    }
}
