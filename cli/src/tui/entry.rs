use std::collections::HashMap;

use settings_core::job::Key;
use settings_core::keys::{self, Said as Hint};
use settings_core::list::{Action, Bar, Item, List, WHOLE, filled};
use settings_core::row::{Kind, Row, Whose};
use settings_core::steps::SHOWN;
use settings_core::{NO, Part, YES, arrange::Order, desktop, pages, search};
use solanum_common::status::Status;
use solanum_common::words::t;

use super::held::{Held, Run};
use super::text::{Words, console, pad, wide};

const FOUND: [Status; 3] = [Status::Pass, Status::Fail, Status::Warn];
const CELLS: usize = 10;
pub const TALL: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    At(Key),
    Run(Key),
}

pub struct Entry {
    pub spot: Spot,
    pub label: String,
    pub now: String,
    pub found: Option<Option<Status>>,
    pub status: Option<Status>,
    pub detail: String,
    pub sentence: bool,
    pub bar: String,
    pub value: Words,
    pub column: usize,
    pub press: Words,
    pub steps: Vec<(Option<Status>, String)>,
    pub under: Vec<String>,
    pub notes: Vec<String>,
    pub log: Vec<String>,
    pub graph: Vec<Option<Bar>>,
    pub help: String,
    pub inside: bool,
    pub waits: bool,
    pub acts: bool,
    pub hints: Vec<Hint>,
}

pub enum Line {
    Heading(String),
    Entry(Box<Entry>),
}

fn lit() -> (&'static str, &'static str) {
    match console() {
        true => ("█", "░"),
        false => ("■", "□"),
    }
}

fn cells(on: usize) -> String {
    let (full, empty) = lit();
    full.repeat(on) + &empty.repeat(CELLS.saturating_sub(on))
}

fn button(text: &str) -> Words {
    Words::framed("[ ", text, " ]")
}

fn leads(action: &Action) -> Words {
    match action.goes {
        Some(_) => Words::quiet("›"),
        None => button(&action.label),
    }
}

fn named<'a>(choices: &'a [(String, String)], value: &'a str) -> &'a str {
    let found = choices.iter().find(|(each, _)| each == value);
    found.map_or(value, |(_, label)| label.as_str())
}

fn switch(choices: &[(String, String)], value: &str) -> Words {
    let word = |each: &str, usual: &str| {
        let own = choices.iter().find(|(own, _)| own == each);
        own.map_or(t(usual, &[]), |(_, label)| label.clone())
    };
    let (on, off) = (word(YES, "On"), word(NO, "Off"));
    let room = wide(&on).max(wide(&off));
    let (square, word) = match value == YES {
        true => (lit().0, on),
        false => (lit().1, off),
    };
    Words::loud(&format!("{square} {}", pad(&word, room)))
}

fn shown(kind: Kind, choices: &[(String, String)], value: &str) -> Words {
    let unset = || t("Not set", &[]);
    match kind {
        Kind::Toggle => switch(choices, value),
        Kind::Choice => match named(choices, value) {
            "" => Words::quiet(&format!("‹ {} ›", unset())),
            named => Words::framed("‹ ", named, " ›"),
        },
        _ if value.is_empty() => Words::quiet(&unset()),
        _ => Words::loud(value),
    }
}

fn slid(row: &Row, value: &str) -> Words {
    let [min, max] = [row.min, row.max].map(Option::unwrap_or_default);
    let part = (value.parse().unwrap_or(min) - min) / (max - min).max(f64::EPSILON);
    let on = (part.clamp(0.0, 1.0) * CELLS as f64).round() as usize;
    let last = max.to_string();
    let near = row.stepped(&last, -1.0).unwrap_or_default();
    let readings = [&last, &near, value].map(|each| wide(&row.reading(each)));
    let reading = row.reading(value);
    let blank = readings.into_iter().max().unwrap_or(0) - wide(&reading);
    let blank = " ".repeat(blank);
    Words::loud(&format!("{} {blank}{reading}", cells(on)))
}

fn placed(row: &Row, choices: &[(String, String)], value: &str) -> Vec<String> {
    let order = Order::new(value, row.lines.len(), &[]);
    let labels = row.lines.iter().map(|line| t(line, &[]));
    let lines = labels.zip(&order.lines).map(|(label, names)| {
        let names: Vec<&str> = names.iter().map(|name| named(choices, name)).collect();
        match names.is_empty() {
            true => t("%s: nothing", &[&label]),
            false => format!("{label}: {}", names.join(", ")),
        }
    });
    lines.collect()
}

impl Entry {
    fn new(spot: Spot, label: &str) -> Entry {
        Entry {
            spot,
            label: label.to_string(),
            now: String::new(),
            found: None,
            status: None,
            detail: String::new(),
            sentence: false,
            bar: String::new(),
            value: Words::default(),
            column: 0,
            press: Words::default(),
            steps: Vec::new(),
            under: Vec::new(),
            notes: Vec::new(),
            log: Vec::new(),
            graph: Vec::new(),
            help: String::new(),
            inside: false,
            waits: false,
            acts: true,
            hints: Vec::new(),
        }
    }

    fn says(&mut self, held: &Held, key: &Key, why: &str) {
        let said = held.said.get(key);
        self.status = said.and_then(|said| said.status()).or(self.status);
        let words = said.map_or("", |said| said.words());
        let words = if words.is_empty() { why } else { words };
        let mut under: Vec<String> = words.lines().map(str::to_string).collect();
        under.append(&mut self.under);
        self.under = under;
    }

    fn row(held: &Held, row: &Row, why: &str) -> Entry {
        let key = Key::Row(row.name.clone());
        let mut entry = Entry::new(Spot::At(key.clone()), &t(&row.label, &[]));
        entry.help = t(&row.help, &[]);
        if row.whose == Whose::Computer {
            entry.help = format!("{}. {}", t("All users", &[]), entry.help);
        }
        entry.hints = keys::row(row);
        let value = held.values.get(&row.name);
        if desktop::without() && row.needs_desktop() {
            entry.acts = false;
            entry.value = Words::quiet(&desktop::words());
        } else if row.kind == Kind::Button {
            let press = if row.press.is_empty() {
                "Open"
            } else {
                &row.press
            };
            entry.value = button(&t(press, &[]));
        } else if let Some(Ok(value)) = value {
            entry.valued(held, row, &key, value);
        } else {
            entry.acts = false;
            entry.waits = value.is_none() && row.valued();
            entry.value = match value {
                _ if !row.valued() => Words::default(),
                None => Words::quiet(&held.reading(&row.page)),
                Some(_) => Words::quiet(&t("Not known", &[])),
            };
        }
        if !entry.acts {
            entry.hints = keys::said(keys::hints(Kind::Note));
        }
        entry.says(held, &key, why);
        let value = |name: &str| held.values.get(name)?.clone().ok();
        let means = row.clashes(value).filter(|_| entry.status.is_none());
        if let Some(means) = means {
            entry.status = Some(Status::Warn);
            entry.under.insert(0, means);
        }
        entry
    }

    fn valued(&mut self, held: &Held, row: &Row, key: &Key, value: &str) {
        let choices = held.options(key);
        self.status = (row.warn.as_deref() == Some(value)).then_some(Status::Warn);
        match row.kind {
            Kind::Arrange => {
                self.notes = placed(row, &choices, value);
                self.value = button(&t("Arrange", &[]));
                self.hints = keys::said(&keys::ARRANGE);
            }
            Kind::Slider => self.value = slid(row, value),
            _ => self.value = shown(row.kind, &choices, value),
        }
    }

    fn item(held: &Held, key: Key, item: &Item, why: &str) -> Entry {
        let mut entry = Entry::new(Spot::At(key.clone()), &item.label);
        entry.inside = matches!(key, Key::Inside(..));
        entry.status = item.mark;
        entry.detail = item.detail.replace('\n', ", ");
        entry.help = item.detail.clone();
        entry.hints = keys::item(item);
        entry.graph = item.graph.clone();
        entry.acts = item.control.is_some() || !item.actions.is_empty();
        if let Some(control) = &item.control {
            entry.value = shown(control.kind, &control.choices, &item.value);
        } else {
            let first = item.actions.first();
            entry.press = first.map_or(Words::default(), leads);
            entry.sentence = first.is_some_and(|action| action.goes.is_some());
            match item.now {
                true => entry.now = item.value.to_uppercase(),
                false => entry.value = Words::loud(&item.value),
            }
        }
        if let Some(part) = item.share {
            entry.bar = cells(filled(part, CELLS));
        }
        entry.says(held, &key, why);
        entry
    }

    fn in_column(mut self, mark: Option<Status>) -> Entry {
        let found = mark.filter(|mark| FOUND.contains(mark));
        self.status = self.status.filter(|status| Some(*status) != found);
        self.found = Some(found);
        self
    }

    fn head(held: &Held, list: &List, why: &str) -> Entry {
        let key = Key::Item(list.name.clone(), String::new());
        let mut entry = Entry::item(held, key, &list.head(), why);
        entry.help = t(&list.help, &[]);
        let Some(items) = held.items.get(&list.name) else {
            entry.detail = held.reading(&list.page);
            return entry;
        };
        let nothing = items.as_ref().is_ok_and(Vec::is_empty);
        if nothing && entry.under.is_empty() {
            let says = list.says(items);
            if entry.help == says {
                entry.help.clear();
            }
            entry.notes.push(says);
        }
        entry
    }

    fn run(key: &Key, run: &Run) -> Entry {
        let steps = &run.steps;
        let (status, words) = match &run.said {
            Some((status, words)) => (*status, words.clone()),
            None => (Status::Running, steps.doing()),
        };
        let words = match words.is_empty() {
            true => t("Starting", &[]),
            false => words,
        };
        let mut entry = Entry::new(Spot::Run(key.clone()), &words);
        let word = match (run.running, run.stopping) {
            (true, true) => "Stopping",
            (true, false) => "Stop",
            _ => "Close",
        };
        entry.press = button(&t(word, &[]));
        entry.hints = vec![("Enter", t(word, &[]).to_lowercase())];
        entry.inside = true;
        entry.status = Some(status);
        entry.steps = earlier(&steps.steps, &words);
        entry.under = steps.said.clone();
        if let Some((_, done, total)) = &steps.progress {
            let part = done * u64::from(WHOLE) / (*total).max(1);
            let on = cells(filled(part.min(WHOLE.into()) as u16, CELLS));
            let part = t("%s of %s", &[done, total]);
            entry.under.push(format!("{on}  {part}"));
        }
        entry.log = steps.lines.iter().cloned().collect();
        entry
    }
}

fn earlier(steps: &[(Option<Status>, String)], now: &str) -> Vec<(Option<Status>, String)> {
    let steps = match steps.split_last() {
        Some(((_, last), before)) if now.starts_with(last.as_str()) => before,
        _ => steps,
    };
    steps[steps.len().saturating_sub(SHOWN)..].to_vec()
}

fn alike(items: &[&Item]) -> bool {
    let word = |item: &&Item| Some(item.actions.first()?.label.clone());
    let mut words = items.iter().map(word);
    let first = words.next().flatten();
    items.len() > 1 && words.all(|word| word == first)
}

fn column(items: &[&Item]) -> usize {
    let shared = items.iter().filter(|item| item.share.is_some());
    shared.map(|item| wide(&item.value)).max().unwrap_or(0)
}

pub fn drawn(bars: &[Option<Bar>], width: usize) -> Vec<Words> {
    let wide = bars.len().div_ceil(width.max(1)).max(1);
    let tallest = |bars: &[Option<Bar>]| {
        let there = bars.iter().flatten();
        there.max_by_key(|bar| bar.level).copied()
    };
    let tops = bars.chunks(wide).map(tallest);
    let tops = tops.map(|bar| bar.map_or(0, |bar| bar.high(TALL * 2)));
    let tops: Vec<usize> = tops.collect();
    let [high, low] = if console() {
        ["█"; 2]
    } else {
        ["▀", "▄"]
    };
    let cell = |top: usize, up: usize| match top.checked_sub(up * 2) {
        Some(2) => (high, false),
        Some(1) => (low, false),
        Some(3..) => ("░", true),
        _ => (" ", true),
    };
    let row = |up| {
        let cells = tops.iter().map(|top| cell(*top, up));
        cells.fold(Words::default(), Words::then)
    };
    (0..TALL).rev().map(row).collect()
}

struct Page<'a> {
    held: &'a Held,
    page: pages::Page,
    typed: &'a str,
    lines: Vec<Line>,
    section: String,
}

impl Page<'_> {
    fn finds(&self, label: &str, words: &[String]) -> bool {
        if self.typed.is_empty() {
            return true;
        }
        let words = [words, &[label.to_string()]].concat();
        search::finds(self.typed, &t(self.page.label, &[]), &words)
    }

    fn add(&mut self, section: &str, entry: Entry) {
        let heading = match (self.typed.is_empty(), section) {
            (true, "") => String::new(),
            (true, section) => t(section, &[]),
            (false, "") => t(self.page.label, &[]),
            (false, section) => format!("{} / {}", t(self.page.label, &[]), t(section, &[])),
        };
        if heading != self.section || self.lines.is_empty() {
            self.lines.push(Line::Heading(heading.clone()));
            self.section = heading;
        }
        let Spot::At(key) = entry.spot.clone() else {
            return;
        };
        self.lines.push(Line::Entry(Box::new(entry)));
        if let Some(run) = self.held.runs.get(&key) {
            let run = Entry::run(&key, run);
            self.lines.push(Line::Entry(Box::new(run)));
        }
    }

    fn list(&mut self, list: &List, why: &str) {
        let part = Part::List(list);
        if self.held.shows(&part) && self.finds("", &part.words()) {
            self.add(&list.section, Entry::head(self.held, list, why));
        }
        let items = self.held.items.get(&list.name);
        let items: Vec<&Item> = items.into_iter().flatten().flatten().collect();
        let same = alike(&items);
        let column = if same { column(&items) } else { 0 };
        let marks = items.iter().filter_map(|item| item.mark);
        let marks = marks.filter(|mark| FOUND.contains(mark)).count() > 0;
        for item in items {
            let key = Key::Item(list.name.clone(), item.id.clone());
            let place = (list.name.clone(), item.id.clone());
            let open = self.held.open.contains(&place);
            if !self.finds(&item.label, &list.words(item)) {
                continue;
            }
            let read = self.held.inside.get(&place);
            let why = read.and_then(|read| read.as_ref().err());
            let why = why.map_or("", String::as_str);
            let mut entry = Entry::item(self.held, key, &item.dressed(open), why);
            entry.column = column;
            if same && !open {
                entry.press = Words::default();
            }
            let entry = match marks {
                true => entry.in_column(item.mark),
                false => entry,
            };
            self.add(&list.section, entry);
            for own in read.into_iter().flatten().flatten() {
                let key = Key::Inside(list.name.clone(), item.id.clone(), own.id.clone());
                let entry = Entry::item(self.held, key, own, "");
                let entry = match marks {
                    true => entry.in_column(own.mark),
                    false => entry,
                };
                self.add(&list.section, entry);
            }
        }
    }
}

pub fn lines(held: &Held, page: pages::Page, typed: &str) -> Vec<Line> {
    let parts = held.model.settings().parts(page.id);
    let whys: HashMap<&str, &str> = held.whys.once(&parts).into_iter().collect();
    let mut made = Page {
        held,
        page,
        typed,
        lines: Vec::new(),
        section: String::new(),
    };
    for part in &parts {
        let why = whys.get(part.name()).copied().unwrap_or_default();
        match part {
            Part::List(list) => made.list(list, why),
            Part::Row(row) => {
                if held.shows(part) && made.finds("", &part.words()) {
                    made.add(&row.section, Entry::row(held, row, why));
                }
            }
        }
    }
    made.lines
}
