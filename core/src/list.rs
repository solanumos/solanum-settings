use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use solanum_common::events::{Event, Kind};
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::check::{named, one_line};
use crate::{own, pages};

pub const ID: &str = "{id}";
pub const TEXT: &str = "{text}";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Asks {
    Sure,
    Text,
    Password,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Fields {
    One(String),
    Many(Vec<String>),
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
    pub only: String,
    pub asks: Option<Asks>,
    #[serde(default)]
    pub question: String,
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
    pub label: String,
    pub help: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub empty: String,
    #[serde(default)]
    pub hide: bool,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub every: u64,
    #[serde(default)]
    pub own: bool,
    #[serde(default)]
    pub get: Vec<String>,
    #[serde(default)]
    pub at: String,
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
    pub asks: Option<Event>,
    pub goes: Option<(String, String)>,
    pub steps: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub value: String,
    pub mark: Option<Status>,
    pub graph: Vec<Option<Bar>>,
    pub picture: Option<PathBuf>,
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

impl Asks {
    pub fn event(self, question: &str, answer: &str) -> Event {
        match self {
            Asks::Sure => Event::new(Kind::Choose, question).with(&[answer]),
            Asks::Text => Event::new(Kind::Input, question).with(&[answer]),
            Asks::Password => Event::new(Kind::Password, question),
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
        self.asks = Some(Asks::Sure.event(question, &self.label));
        self
    }

    pub fn text(mut self, question: &str, value: &str) -> Action {
        self.asks = Some(Asks::Text.event(question, value));
        self
    }

    pub fn password(mut self, question: &str) -> Action {
        self.asks = Some(Asks::Password.event(question, ""));
        self
    }

    pub fn to(page: &str, row: &str, label: &str) -> Action {
        Action {
            goes: Some((page.to_string(), row.to_string())),
            ..Action::new("open", label)
        }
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

    pub fn detail(mut self, detail: &str) -> Item {
        self.detail = detail.to_string();
        self
    }

    pub fn value(mut self, value: &str) -> Item {
        self.value = value.to_string();
        self
    }

    pub fn picture(mut self, file: &Path) -> Item {
        self.picture = Some(file.to_path_buf());
        self
    }

    pub fn does(mut self, action: Action) -> Item {
        self.actions.push(action);
        self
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
    pub fn action(&self, label: &str) -> Action {
        let words = t(&self.label, &[]);
        let question = t(&self.question, &[&label]);
        let answer = match self.asks {
            Some(Asks::Sure) => words.as_str(),
            _ => "",
        };
        Action {
            name: self.name.clone(),
            asks: self.asks.map(|asks| asks.event(&question, answer)),
            label: words,
            goes: None,
            steps: self.events,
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
        if has(TEXT) != (self.asks == Some(Asks::Text)) {
            return Err(format!("{name}: {TEXT} goes with asks = \"text\""));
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
    pub fn whole(&self) -> Vec<Action> {
        let whole = self.actions.iter().filter(|does| does.whole);
        whole.map(|does| does.action(&self.label)).collect()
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
        if !one_line(&self.label) || !one_line(&self.help) {
            return Err("its label and help must each be one line".to_string());
        }
        if self.own != self.get.is_empty() {
            return Err("its items come from a command in get".to_string());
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
