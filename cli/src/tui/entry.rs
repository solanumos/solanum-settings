use std::collections::HashMap;

use settings_core::group::Group;
use settings_core::job::Key;
use settings_core::keys::{self, Said as Hint};
use settings_core::list::{Action, Bar, Item, List, Look, WHOLE, filled};
use settings_core::row::{Kind, Row, Whose};
use settings_core::steps::SHOWN;
use settings_core::whys::plain;
use settings_core::{NO, Part, YES, arrange::Order, desktop, pages, search};
use solanum_common::status::Status;
use solanum_common::words::t;

use super::held::{Held, Run};
use super::text::{GUTTER, Words, console, pad, wide};

const LAST: &str = "last";
const CELLS: usize = 10;
pub const TALL: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    At(Key),
    Run(Key),
}

impl Spot {
    pub fn over(&self) -> Option<Spot> {
        match self {
            Spot::Run(key) => Some(Spot::At(key.clone())),
            Spot::At(Key::Inside(list, item, _)) => {
                Some(Spot::At(Key::Item(list.clone(), item.clone())))
            }
            Spot::At(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kin {
    Row,
    Heading,
    Answer,
}

pub struct Entry {
    pub spot: Spot,
    pub kin: Kin,
    pub label: String,
    pub now: String,
    pub found: Option<Option<Status>>,
    pub status: Option<Status>,
    pub detail: String,
    pub sentence: bool,
    pub bar: String,
    pub share: Option<u16>,
    pub value: Words,
    pub column: usize,
    pub needs: usize,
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
    Heading(String, String),
    Fact(String, String),
    Awaited,
    Entry(Box<Entry>),
}

fn lit() -> (&'static str, &'static str) {
    match console() {
        true => ("█", "░"),
        false => ("■", "□"),
    }
}

fn cells(on: usize, all: usize) -> String {
    let (full, empty) = lit();
    full.repeat(on) + &empty.repeat(all.saturating_sub(on))
}

pub fn shared(part: u16, all: usize) -> String {
    cells(filled(part, all), all)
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
    Words::loud(&format!("{} {blank}{reading}", cells(on, CELLS)))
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
            kin: Kin::Row,
            label: label.to_string(),
            now: String::new(),
            found: None,
            status: None,
            detail: String::new(),
            sentence: false,
            bar: String::new(),
            share: None,
            value: Words::default(),
            column: 0,
            needs: 0,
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
        let words = match words.is_empty() && plain(why) {
            true => why,
            false => words,
        };
        if words.is_empty() && !why.is_empty() {
            self.steps.push((Some(Status::Warn), why.to_string()));
        }
        let mut under: Vec<String> = words.lines().map(str::to_string).collect();
        under.append(&mut self.under);
        self.under = under;
    }

    fn bare(&self) -> bool {
        self.steps.is_empty() && self.under.is_empty() && self.notes.is_empty()
    }

    fn row(held: &Held, row: &Row, shared: bool, why: &str) -> Entry {
        let key = Key::Row(row.name.clone());
        let mut entry = Entry::new(Spot::At(key.clone()), &t(&row.label, &[]));
        entry.help = t(&row.help, &[]);
        if row.whose == Whose::Computer && !shared {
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
        entry.help = match item.whole.is_empty() {
            true => item.detail.clone(),
            false => item.whole.clone(),
        };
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
            entry.bar = shared(part, CELLS);
        }
        entry.says(held, &key, why);
        entry
    }

    fn head(held: &Held, list: &List, why: &str) -> Entry {
        let key = Key::Item(list.name.clone(), String::new());
        let mut entry = Entry::item(held, key, &list.head(), why);
        entry.help = t(&list.help, &[]);
        let Some(items) = held.items.get(&list.name) else {
            if held.slow(&list.page) {
                entry.steps.push((Some(Status::Running), list.looks()));
            }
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

    fn answers(&mut self, item: &Item) {
        self.kin = Kin::Answer;
        self.label = match item.value.is_empty() {
            true => item.label.clone(),
            false => item.value.clone(),
        };
        self.status = self.status.or(item.mark);
        self.notes = item.detail.lines().map(str::to_string).collect();
        self.share = item.share;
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
        let earlier = steps.earlier(&words);
        entry.steps = earlier[earlier.len().saturating_sub(SHOWN)..].to_vec();
        entry.under = steps.said.clone();
        entry.share = steps.part().map(|part| (part * f64::from(WHOLE)) as u16);
        entry.log = steps.lines.iter().cloned().collect();
        entry
    }
}

struct Alike {
    press: bool,
    column: usize,
    needs: usize,
    marks: bool,
}

fn needs(item: &Item) -> usize {
    let press = item
        .actions
        .first()
        .map_or(0, |action| leads(action).wide());
    let parts = [wide(&item.label), wide(&item.value), press];
    let parts = parts.into_iter().filter(|part| *part > 0);
    parts.map(|part| part + GUTTER).sum::<usize>()
}

impl Alike {
    fn of(items: &[Item]) -> Alike {
        let word = |item: &Item| Some(item.actions.first()?.label.clone());
        let mut words = items.iter().map(word);
        let first = words.next().flatten();
        let press = items.len() > 1 && words.all(|word| word == first);
        let shared = items.iter().filter(|item| press && item.share.is_some());
        Alike {
            press,
            column: shared.map(|item| wide(&item.value)).max().unwrap_or(0),
            needs: items.iter().map(needs).max().unwrap_or(0),
            marks: items.iter().any(|item| item.mark.is_some()),
        }
    }

    fn marked(&self, mut entry: Entry, item: &Item) -> Entry {
        if self.marks {
            entry.status = entry.status.filter(|status| Some(*status) != item.mark);
            entry.found = Some(item.mark);
        }
        entry
    }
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
    section: Option<String>,
}

impl Page<'_> {
    fn finds(&self, label: &str, words: &[String]) -> bool {
        if self.typed.is_empty() {
            return true;
        }
        let words = [words, &[label.to_string()]].concat();
        search::finds(self.typed, &t(self.page.label, &[]), &words)
    }

    fn over<'b>(&self, list: &'b List, over: &'b str) -> &'b str {
        match self.typed.is_empty() {
            true => over,
            false => &list.section,
        }
    }

    fn under(&mut self, text: &str, shared: bool) {
        let (page, text) = (t(self.page.label, &[]), t(text, &[]));
        let text = match (self.typed.is_empty(), text.as_str()) {
            (true, _) => text,
            (false, "") => page,
            (false, text) => format!("{page} / {text}"),
        };
        if self.section.as_ref() != Some(&text) {
            let whose = if shared {
                t("All users", &[])
            } else {
                String::new()
            };
            self.lines.push(Line::Heading(text.clone(), whose));
            self.section = Some(text);
        }
    }

    fn add(&mut self, entry: Entry) {
        let Spot::At(key) = entry.spot.clone() else {
            return;
        };
        self.lines.push(Line::Entry(Box::new(entry)));
        self.run(&key);
    }

    fn run(&mut self, key: &Key) {
        if let Some(run) = self.held.runs.get(key) {
            let run = Entry::run(key, run);
            self.lines.push(Line::Entry(Box::new(run)));
        }
    }

    fn head(&mut self, list: &List, over: &str, answer: Option<&Item>, why: &str) {
        let part = Part::List(list);
        let read = self.held.items.contains_key(&list.name);
        if self.typed.is_empty() && !read {
            self.lines.push(Line::Awaited);
        }
        if !self.finds("", &part.words()) {
            return;
        }
        if !self.held.shows(&part) {
            return self.run(&Key::Item(list.name.clone(), String::new()));
        }
        let mut entry = Entry::head(self.held, list, why);
        if let Some(answer) = answer {
            entry.answers(answer);
        }
        let named = self.typed.is_empty() && over.is_empty();
        let lent = self.held.lent.as_ref() == Some(&list.name);
        if named && part.heads() && list.look != Look::Answer {
            if !lent && !entry.acts && entry.bare() {
                return self.under(&list.label, false);
            }
            entry.kin = Kin::Heading;
            entry.label = entry.label.to_uppercase();
        }
        if entry.kin != Kin::Heading {
            self.under(self.over(list, over), false);
        } else if !self.lines.is_empty() {
            self.lines.push(Line::Heading(String::new(), String::new()));
        }
        self.add(entry);
    }

    fn list(&mut self, list: &List, over: &str, why: &str) {
        let shown = self.held.shows(&Part::List(list));
        let read = self.held.items.get(&list.name).filter(|_| shown);
        let read = read.and_then(|read| read.as_deref().ok());
        let (answer, items) = list.shown(read.unwrap_or_default());
        if list.look == Look::Facts {
            return self.facts(list, over, items);
        }
        self.head(list, over, answer, why);
        let fitting = items.iter().filter(|item| {
            let words = list.words(item);
            self.finds(&item.label, &words)
        });
        let fitting: Vec<&Item> = fitting.collect();
        let look = Alike::of(items);
        for item in fitting {
            if !self.typed.is_empty() {
                self.under(&list.section, false);
            }
            self.item(list, item, &look);
        }
        if let Some(end) = list.end().filter(|_| shown && self.typed.is_empty()) {
            let key = Key::Inside(list.name.clone(), String::new(), LAST.to_string());
            let mut end = Entry::item(self.held, key, &end, "");
            end.inside = false;
            self.add(end);
        }
    }

    fn facts(&mut self, list: &List, over: &str, facts: &[Item]) {
        let fits = |fact: &&Item| self.finds(&fact.label, &Part::List(list).words());
        let facts: Vec<&Item> = facts.iter().filter(fits).collect();
        if facts.is_empty() {
            return;
        }
        self.under(self.over(list, over), false);
        let room = facts.iter().map(|fact| wide(&fact.label)).max();
        let line = |fact: &Item| {
            let name = pad(&fact.label, room.unwrap_or(0) + GUTTER);
            Line::Fact(name, fact.value.clone())
        };
        self.lines.extend(facts.into_iter().map(line));
    }

    fn item(&mut self, list: &List, item: &Item, look: &Alike) {
        let place = (list.name.clone(), item.id.clone());
        let open = self.held.open.contains(&place);
        let read = self.held.inside.get(&place);
        let why = read.and_then(|read| read.as_ref().err());
        let why = why.map_or("", String::as_str);
        let key = Key::Item(list.name.clone(), item.id.clone());
        let mut entry = Entry::item(self.held, key, &item.dressed(open), why);
        entry.column = look.column;
        entry.needs = look.needs.saturating_sub(GUTTER);
        if look.press && !open {
            entry.press = Words::default();
        }
        self.add(look.marked(entry, item));
        for own in read.into_iter().flatten().flatten() {
            let key = Key::Inside(list.name.clone(), item.id.clone(), own.id.clone());
            let entry = Entry::item(self.held, key, own, "");
            self.add(look.marked(entry, own));
        }
    }

    fn group(&mut self, group: &Group, whys: &HashMap<&str, &str>) {
        for part in &group.parts {
            let why = whys.get(part.name()).copied().unwrap_or_default();
            match part {
                Part::List(list) => self.list(list, group.text, why),
                Part::Row(row) => {
                    if self.held.shows(part) && self.finds("", &part.words()) {
                        let entry = Entry::row(self.held, row, group.shared, why);
                        self.under(group.text, group.shared);
                        self.add(entry);
                    }
                }
            }
        }
    }
}

pub fn lines(held: &Held, page: pages::Page, typed: &str) -> Vec<Line> {
    let settings = held.model.settings();
    let parts = settings.parts(page.id);
    let whys: HashMap<&str, &str> = held.whys.once(&parts).into_iter().collect();
    let mut made = Page {
        held,
        page,
        typed,
        lines: Vec::new(),
        section: None,
    };
    for group in settings.groups(page.id) {
        made.section = made.section.filter(|_| !typed.is_empty());
        made.group(&group, &whys);
    }
    made.lines
}
