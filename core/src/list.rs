use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::check::{conditions, fitting, named, one_line};
use crate::question::{Asks, Question};
use crate::row::Kind;
use crate::values::{NO, YES};
use crate::{own, pages};

pub const ID: &str = "{id}";
pub const TEXT: &str = "{text}";
pub const REMOVE: &str = "remove";
pub const SET: &str = "set";
pub const WHOLE: u16 = 1000;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Fields {
    One(String),
    Many(Vec<String>),
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    #[default]
    Rows,
    Row,
    Answer,
    Facts,
    Tiles,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: Fields,
    #[serde(default)]
    pub detail: Fields,
    #[serde(default)]
    pub value: Fields,
    #[serde(default)]
    pub mark: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Does {
    pub name: String,
    pub label: String,
    #[serde(default)]
    pub whole: bool,
    #[serde(default)]
    pub last: bool,
    #[serde(default)]
    pub only: String,
    #[serde(default)]
    pub needs: Vec<String>,
    pub asks: Option<Asks>,
    #[serde(default)]
    pub question: String,
    #[serde(default)]
    pub leave: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub run: Vec<String>,
    #[serde(default)]
    pub events: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct List {
    pub name: String,
    pub page: String,
    #[serde(default)]
    pub section: String,
    #[serde(default)]
    pub after: String,
    pub label: String,
    #[serde(default)]
    pub help: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub empty: String,
    #[serde(default)]
    pub hide: bool,
    #[serde(default)]
    pub look: Look,
    #[serde(default)]
    pub plain: bool,
    #[serde(default)]
    pub most: usize,
    #[serde(default)]
    pub last: String,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub when: Vec<String>,
    #[serde(default)]
    pub every: u64,
    #[serde(default)]
    pub own: bool,
    #[serde(default)]
    pub get: Vec<String>,
    #[serde(default)]
    pub at: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub item: Shape,
    #[serde(default)]
    pub marks: BTreeMap<String, String>,
    #[serde(default, rename = "action")]
    pub actions: Vec<Does>,
    #[serde(skip)]
    pub from: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub level: u8,
    pub charging: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Action {
    pub name: String,
    pub label: String,
    pub asks: Option<Question>,
    pub leave: String,
    pub goes: Option<(String, String)>,
    pub steps: bool,
    pub inside: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub kind: Kind,
    pub choices: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub helps: bool,
    pub short: Option<String>,
    pub said: Vec<String>,
    pub whole: String,
    pub value: String,
    pub now: bool,
    pub answer: bool,
    pub mark: Option<Status>,
    pub graph: Vec<Option<Bar>>,
    pub ticks: Vec<(usize, String)>,
    pub share: Option<u16>,
    pub picture: Option<PathBuf>,
    pub keywords: String,
    pub control: Option<Control>,
    pub actions: Vec<Action>,
}

impl Default for Fields {
    fn default() -> Fields {
        Fields::Many(Vec::new())
    }
}

impl Fields {
    pub fn names(&self) -> Vec<&str> {
        match self {
            Fields::One(name) => vec![name.as_str()],
            Fields::Many(names) => names.iter().map(String::as_str).collect(),
        }
    }
}

impl Action {
    pub fn new(name: &str, label: &str) -> Action {
        Action {
            name: name.to_string(),
            label: label.to_string(),
            ..Action::default()
        }
    }

    pub fn sure(mut self, question: &str) -> Action {
        self.asks = Some(Asks::Sure.question(question, &[&self.label]));
        self
    }

    pub fn text(mut self, question: &str, value: &str) -> Action {
        self.asks = Some(Asks::Text.question(question, &[value]));
        self
    }

    pub fn password(mut self, question: &str) -> Action {
        self.asks = Some(Asks::Password.question(question, &[]));
        self
    }

    pub fn inside(label: &str) -> Action {
        Action {
            inside: true,
            ..Action::new("inside", label)
        }
    }

    pub fn to(page: &str, row: &str, label: &str) -> Action {
        Action {
            goes: Some((page.to_string(), row.to_string())),
            ..Action::new("open", label)
        }
    }

    pub fn left(actions: &[Action]) -> &str {
        let mut words = actions.iter().map(|action| action.leave.as_str());
        words.find(|word| !word.is_empty()).unwrap_or_default()
    }
}

impl Item {
    pub fn new(id: &str, label: &str) -> Item {
        Item {
            id: id.to_string(),
            label: label.to_string(),
            ..Item::default()
        }
    }

    fn held(id: &str, label: &str, kind: Kind, value: &str) -> Item {
        let choices = Vec::new();
        Item {
            control: Some(Control { kind, choices }),
            ..Item::new(id, label)
        }
        .value(value)
    }

    pub fn toggle(id: &str, label: &str, on: bool) -> Item {
        Item::held(id, label, Kind::Toggle, if on { YES } else { NO })
    }

    pub fn words(id: &str, label: &str, value: &str) -> Item {
        Item::held(id, label, Kind::Text, value)
    }

    pub fn choice(id: &str, label: &str, choices: Vec<(String, String)>, value: &str) -> Item {
        let mut item = Item::held(id, label, Kind::Choice, value);
        if let Some(control) = &mut item.control {
            control.choices = choices;
        }
        item
    }

    pub fn detail(mut self, detail: &str) -> Item {
        self.detail = detail.to_string();
        self
    }

    pub fn help(self, words: &str) -> Item {
        Item {
            helps: true,
            ..self.detail(words)
        }
    }

    pub fn value(mut self, value: &str) -> Item {
        self.value = value.to_string();
        self
    }

    pub fn now(self, word: &str) -> Item {
        Item {
            now: !word.is_empty(),
            ..self.value(word)
        }
    }

    pub fn short(mut self, words: &str) -> Item {
        self.short = Some(words.to_string());
        self
    }

    pub fn answer(self) -> Item {
        Item {
            answer: true,
            ..self
        }
    }

    pub fn share(mut self, part: u64, whole: u64) -> Item {
        let most = u128::from(WHOLE);
        let share = u128::from(part) * most / u128::from(whole.max(1));
        self.share = Some(share.min(most) as u16);
        self
    }

    pub fn picture(mut self, file: &Path) -> Item {
        self.picture = Some(file.to_path_buf());
        self
    }

    pub fn keywords(mut self, words: &str) -> Item {
        self.keywords = words.to_string();
        self
    }

    pub fn does(mut self, action: Action) -> Item {
        self.actions.push(action);
        self
    }

    pub fn has_more(&self) -> bool {
        self.actions.len() > 1 || !self.whole.is_empty()
    }

    pub fn others(&self) -> impl Iterator<Item = &Action> {
        let first = match self.id.is_empty() {
            true => self.actions.len(),
            false => usize::from(!self.now),
        };
        self.actions.iter().skip(first)
    }

    pub fn opens(&self) -> bool {
        self.actions.iter().any(|action| action.inside)
    }

    pub fn dressed(&self, open: bool) -> Item {
        let mut item = self.clone();
        for action in item.actions.iter_mut().filter(|action| action.inside) {
            if open {
                action.label = t("Close", &[]);
            }
        }
        item
    }
}

impl Bar {
    pub fn high(self, rows: usize) -> usize {
        let high = (usize::from(self.level) * rows + 50) / 100;
        high.max(1)
    }

    pub fn lit(self, across: usize, up: usize, rows: usize) -> bool {
        up < self.high(rows) && (!self.charging || (across + up) % 2 == 0)
    }
}

pub fn filled(part: u16, across: usize) -> usize {
    let whole = usize::from(WHOLE);
    let cells = (usize::from(part) * across + whole / 2) / whole;
    cells.clamp(usize::from(part > 0), across.max(1))
}

impl Control {
    pub fn allows(&self, value: &str) -> bool {
        match self.kind {
            Kind::Toggle => [YES, NO].contains(&value),
            Kind::Choice => self.choices.iter().any(|(each, _)| each == value),
            _ => !value.contains(['\n', '\r', '\0']) && value.trim() == value,
        }
    }
}

pub const MARKS: [(&str, Status); 6] = [
    ("pass", Status::Pass),
    ("fail", Status::Fail),
    ("warn", Status::Warn),
    ("running", Status::Running),
    ("not-run", Status::NotRun),
    ("skip", Status::NotRun),
];

pub fn status(word: &str) -> Option<Status> {
    let found = MARKS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(word));
    found.map(|(_, status)| *status)
}

impl Does {
    pub fn action(&self, label: &str, detail: &str) -> Action {
        let words = t(&self.label, &[]);
        let leave = t(&self.leave, &[]);
        let question = t(&self.question, &[&label, &detail]);
        let items: Vec<&str> = match self.asks {
            Some(Asks::Sure) => vec![words.as_str()],
            _ => self.files.iter().map(String::as_str).collect(),
        };
        Action {
            name: self.name.clone(),
            asks: self.asks.map(|asks| Question {
                leave: leave.clone(),
                ..asks.question(&question, &items)
            }),
            leave,
            label: words,
            steps: self.events,
            ..Action::default()
        }
    }

    fn check(&self, own: bool) -> Result<(), String> {
        let name = &self.name;
        if !named(name) || !one_line(&self.label) {
            return Err(format!("{name:?} isn't an action with a name and a label"));
        }
        if self.asks.is_some() != one_line(&self.question) {
            return Err(format!("{name}: asks and question go together"));
        }
        if !self.leave.is_empty() && !one_line(&self.leave) {
            return Err(format!("{name}: leave is one line"));
        }
        if !self.files.is_empty() && self.asks != Some(Asks::File) {
            return Err(format!("{name}: files goes with asks = \"file\""));
        }
        if own {
            return match self.whole && self.run.is_empty() {
                true => Ok(()),
                false => Err(format!("{name}: an own list names only whole actions")),
            };
        }
        let has = |word: &str| self.run.iter().any(|arg| arg == word);
        if self.run.first().is_none_or(|first| !one_line(first)) {
            return Err(format!("{name}: run is the command it runs"));
        }
        if has(TEXT) != self.asks.is_some_and(Asks::typed) {
            return Err(format!(
                "{name}: {TEXT} goes with asks = \"text\", \"file\" or \"folder\""
            ));
        }
        if has(ID) == self.whole {
            return Err(format!(
                "{name}: {ID} is in run, unless the action is for the whole list"
            ));
        }
        if self.events && self.asks == Some(Asks::Password) {
            return Err(format!(
                "{name}: a command with events asks for its own password"
            ));
        }
        Ok(())
    }
}

impl List {
    pub fn head(&self) -> Item {
        let mut item = Item::new("", &t(&self.label, &[]));
        item.actions = self.beside();
        item
    }

    pub fn heads(&self, items: &Result<Vec<Item>, String>) -> bool {
        !self.hide || !items.as_ref().is_ok_and(Vec::is_empty)
    }

    pub fn leads(&self, items: &Result<Vec<Item>, String>) -> bool {
        !self.hide || items.as_ref().is_ok_and(|items| !items.is_empty())
    }

    pub fn fitting(&self, value: impl Fn(&str) -> Option<String>) -> bool {
        fitting(&self.when, value)
    }

    pub fn looks(&self) -> String {
        let words = match self.name.as_str() {
            "check.findings" => "Looking at the computer",
            "storage.clean" => "Looking for what can go",
            "updates.now" => "Looking for updates",
            _ => "Looking",
        };
        t(words, &[])
    }

    pub fn says(&self, items: &Result<Vec<Item>, String>) -> String {
        let nothing = items.as_ref().is_ok_and(Vec::is_empty);
        match nothing && !self.empty.is_empty() {
            true => t(&self.empty, &[]),
            false if self.look == Look::Tiles => String::new(),
            false => t(&self.help, &[]),
        }
    }

    pub fn shown<'a>(&self, items: &'a [Item]) -> (Option<&'a Item>, &'a [Item]) {
        let most = match self.most {
            0 => items.len(),
            most => most.min(items.len()),
        };
        match &items[..most] {
            [first, rest @ ..] if self.look == Look::Answer && first.answer => (Some(first), rest),
            items => (None, items),
        }
    }

    pub fn whole(&self) -> Vec<Action> {
        let whole = self.actions.iter().filter(|does| does.whole);
        whole.map(|does| does.action(&self.label, "")).collect()
    }

    fn parted(&self, last: bool) -> Vec<Action> {
        let whole = self.actions.iter().filter(|does| does.whole);
        let own = whole.filter(|does| does.last == last);
        own.map(|does| does.action(&self.label, "")).collect()
    }

    pub fn beside(&self) -> Vec<Action> {
        self.parted(false)
    }

    pub fn end(&self) -> Option<Item> {
        let actions = self.parted(true);
        let end = Item::new("", &t(&self.last, &[])).help(&t(&self.help, &[]));
        (!actions.is_empty()).then_some(Item { actions, ..end })
    }

    pub fn does(&self, name: &str, whole: bool) -> Option<&Does> {
        self.actions
            .iter()
            .find(|does| does.name == name && does.whole == whole)
    }

    pub fn check(&self) -> Result<(), String> {
        let name = &self.name;
        if !named(name) {
            return Err(format!("{name} isn't a list's name"));
        }
        self.fits().map_err(|why| format!("{name}: {why}"))
    }

    fn fits(&self) -> Result<(), String> {
        if pages::find(&self.page).is_none() {
            return Err(format!("there's no page {}", self.page));
        }
        let told = self.help.is_empty() || one_line(&self.help);
        if !one_line(&self.label) || !told {
            return Err("its label and help must each be one line".to_string());
        }
        if !conditions(&self.when) {
            return Err("when holds conditions such as other.row=yes".to_string());
        }
        if self.own != self.get.is_empty() {
            return Err("its items come from a command in get".to_string());
        }
        if self.own && !self.why.is_empty() {
            return Err("why is a path in its command's JSON".to_string());
        }
        if self.own && own::list(&self.name).is_none() {
            return Err("Settings has no code for it".to_string());
        }
        if !self.own && (self.item.id.is_empty() || self.item.label.names().is_empty()) {
            return Err("item names the fields of an item's id and label".to_string());
        }
        if self.marks.values().any(|word| status(word).is_none()) {
            return Err("a mark is pass, fail, warn, running or not-run".to_string());
        }
        let last = self.actions.iter().any(|does| does.whole && does.last);
        if last == self.last.is_empty() || (last && self.look != Look::Tiles) {
            return Err("last names the tile after the others, for its own actions".to_string());
        }
        for (at, does) in self.actions.iter().enumerate() {
            does.check(self.own)?;
            if self.actions[..at]
                .iter()
                .any(|other| other.name == does.name)
            {
                return Err(format!("{} is there twice", does.name));
            }
        }
        Ok(())
    }
}
