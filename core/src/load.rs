use std::collections::{BTreeMap, HashMap};
use std::iter::successors;

use serde::Deserialize;
use solanum_common::{fs, log};
use toml::{Table, Value};

use crate::check::named;
use crate::list::List;
use crate::pages::{self, check, home, keyboard};
use crate::row::Row;

pub const FOLDER: &str = "/usr/share/solanum/settings.d";
const MOST: u64 = 1024 * 1024;
const HEADING: &str = "heading";
const OWN: &[(&str, &str)] = &[
    ("about", include_str!("../rows/about.toml")),
    ("accounts", include_str!("../rows/accounts.toml")),
    ("appearance", include_str!("../rows/appearance.toml")),
    ("apps", include_str!("../rows/apps.toml")),
    ("audio", include_str!("../rows/audio.toml")),
    ("bar", include_str!("../rows/bar.toml")),
    ("bluetooth", include_str!("../rows/bluetooth.toml")),
    ("capture", include_str!("../rows/capture.toml")),
    ("clipboard", include_str!("../rows/clipboard.toml")),
    ("desktop", include_str!("../rows/desktop.toml")),
    ("developer", include_str!("../rows/developer.toml")),
    ("focus", include_str!("../rows/focus.toml")),
    ("hardware", include_str!("../rows/hardware.toml")),
    ("home", include_str!("../rows/home.toml")),
    ("idle", include_str!("../rows/idle.toml")),
    ("keyboard", include_str!("../rows/keyboard.toml")),
    ("language", include_str!("../rows/language.toml")),
    ("lock", include_str!("../rows/lock.toml")),
    ("mouse", include_str!("../rows/mouse.toml")),
    ("network", include_str!("../rows/network.toml")),
    ("notifications", include_str!("../rows/notifications.toml")),
    ("phone", include_str!("../rows/phone.toml")),
    ("power", include_str!("../rows/power.toml")),
    ("printers", include_str!("../rows/printers.toml")),
    ("privacy", include_str!("../rows/privacy.toml")),
    ("screen-saver", include_str!("../rows/screen-saver.toml")),
    ("settings", include_str!("../rows/settings.toml")),
    ("sharing", include_str!("../rows/sharing.toml")),
    ("sound", include_str!("../rows/sound.toml")),
    ("startup", include_str!("../rows/startup.toml")),
    ("storage", include_str!("../rows/storage.toml")),
    ("wallpaper", include_str!("../rows/wallpaper.toml")),
];

#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub rows: Vec<Row>,
    pub lists: Vec<List>,
    gone: HashMap<String, String>,
}

#[derive(Clone, Copy, Debug)]
pub enum Part<'a> {
    Row(&'a Row),
    List(&'a List),
}

fn files() -> BTreeMap<String, (String, String)> {
    let mut files: BTreeMap<String, (String, String)> = OWN
        .iter()
        .map(|(name, text)| {
            let place = format!("Settings' own {name}.toml");
            (name.to_string(), (place, text.to_string()))
        })
        .collect();
    let mut found: Vec<_> = std::fs::read_dir(FOLDER)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    found.sort();
    for path in found {
        let name = path.file_name().and_then(|name| name.to_str());
        let Some(name) = name.and_then(|name| name.strip_suffix(".toml")) else {
            continue;
        };
        if !named(name) {
            continue;
        }
        match fs::read_text(&path, MOST) {
            Ok(text) => {
                files.insert(name.to_string(), (path.display().to_string(), text));
            }
            Err(error) => log::warn(format_args!("{} is left out: {error}", path.display())),
        }
    }
    files
}

impl<'a> Part<'a> {
    pub fn name(&self) -> &'a str {
        match self {
            Part::Row(row) => &row.name,
            Part::List(list) => &list.name,
        }
    }

    pub fn section(&self) -> &'a str {
        match self {
            Part::Row(row) => &row.section,
            Part::List(list) => &list.section,
        }
    }

    pub fn page(&self) -> &'a str {
        match self {
            Part::Row(row) => &row.page,
            Part::List(list) => &list.page,
        }
    }

    pub fn terminal(&self) -> bool {
        matches!(self, Part::Row(row) if row.terminal)
    }

    pub fn when(&self) -> &'a [String] {
        match self {
            Part::Row(row) => &row.when,
            Part::List(list) => &list.when,
        }
    }

    fn after(&self) -> &'a str {
        match self {
            Part::Row(row) => &row.after,
            Part::List(list) => &list.after,
        }
    }
}

fn instead<'a>(gone: &'a HashMap<String, String>, after: &'a str) -> &'a str {
    let before = |name: &&'a str| gone.get(*name).map(String::as_str);
    let places = successors(Some(after), before).take(gone.len() + 1);
    places.last().unwrap_or(after)
}

fn follow<'a>(mut parts: Vec<Part<'a>>, gone: &HashMap<String, String>) -> Vec<Part<'a>> {
    let all = parts.clone();
    for part in all {
        let at = |name: &str| parts.iter().position(|each| each.name() == name);
        let beside = |each: &Part| each.section() == part.section();
        let after = instead(gone, part.after());
        let to = match after {
            "" => continue,
            HEADING => parts.iter().position(beside),
            _ => at(after).filter(|to| beside(&parts[*to])),
        };
        if let (Some(from), Some(to)) = (at(part.name()), to) {
            let below = to < from && after != HEADING;
            parts.remove(from);
            parts.insert(to + usize::from(below), part);
        }
    }
    parts
}

impl Settings {
    fn taken(&self, name: &str) -> bool {
        self.rows.iter().any(|row| row.name == name)
            || self.lists.iter().any(|list| list.name == name)
    }

    fn row(&mut self, value: Value, from: &str) -> Result<(), String> {
        let mut row = Row::deserialize(value).map_err(|error| error.message().to_string())?;
        row.settle();
        row.check()?;
        if self.taken(&row.name) {
            return Err(format!("{}: another row or list has that name", row.name));
        }
        row.from = from.to_string();
        self.rows.push(row);
        Ok(())
    }

    fn list(&mut self, value: Value, from: &str) -> Result<(), String> {
        let mut list = List::deserialize(value).map_err(|error| error.message().to_string())?;
        check::settle(&mut list);
        list.check()?;
        if self.taken(&list.name) {
            return Err(format!("{}: another row or list has that name", list.name));
        }
        list.from = from.to_string();
        self.lists.push(list);
        Ok(())
    }

    fn take(&mut self, from: &str, place: &str, table: Table) {
        for (kind, value) in table {
            let Value::Array(entries) = value else {
                log::warn(format_args!("{place}: {kind} is left out: it isn't known"));
                continue;
            };
            for entry in entries {
                let name = entry.get("name").and_then(Value::as_str);
                let name = name.unwrap_or("a row with no name").to_string();
                let taken = match kind.as_str() {
                    "row" => self.row(entry, from),
                    "list" => self.list(entry, from),
                    _ => Err(format!("{kind} isn't known")),
                };
                if let Err(why) = taken {
                    log::warn(format_args!("{place}: {name} is left out: {why}"));
                }
            }
        }
    }

    pub fn only(mut self, page: &str) -> Settings {
        self.rows.retain(|row| row.page == page);
        self.lists.retain(|list| list.page == page);
        self
    }

    pub fn here(mut self) -> Settings {
        let rows = self.rows.iter().filter(|row| !row.here());
        let rows = rows.map(|row| (row.name.clone(), row.after.clone()));
        let lists = self.lists.iter().filter(|list| !list.here());
        let lists = lists.map(|list| (list.name.clone(), list.after.clone()));
        self.gone = rows.chain(lists).collect();
        self.rows.retain(|row| !self.gone.contains_key(&row.name));
        self.rows.iter_mut().for_each(keyboard::describe);
        self.lists
            .retain(|list| !self.gone.contains_key(&list.name));
        self.lists.iter_mut().for_each(List::trim);
        self.lists.iter_mut().for_each(home::describe);
        self
    }

    pub fn parts(&self, page: &str) -> Vec<Part<'_>> {
        let rows = self.rows.iter().filter(|row| row.page == page);
        let lists = self.lists.iter().filter(|list| list.page == page);
        let parts: Vec<Part> = rows.map(Part::Row).chain(lists.map(Part::List)).collect();
        let known = pages::sections(page);
        let place = |part: &Part| {
            let same = |other: &Part| other.section() == part.section();
            let listed = known.iter().position(|name| *name == part.section());
            (
                listed.unwrap_or(known.len()),
                parts.iter().position(same).unwrap_or(0),
            )
        };
        let mut order: Vec<usize> = (0..parts.len()).collect();
        order.sort_by_key(|&at| (place(&parts[at]), at));
        let parts = order.into_iter().map(|at| parts[at]).collect();
        follow(parts, &self.gone)
    }

    pub fn named(&self, page: &str, word: &str) -> Option<Part<'_>> {
        let whole = format!("{page}.{word}");
        let rows = self.rows.iter().map(Part::Row);
        let parts: Vec<Part> = rows.chain(self.lists.iter().map(Part::List)).collect();
        let found = |wanted: &str| parts.iter().find(|part| part.name() == wanted).copied();
        found(word).or_else(|| found(&whole))
    }

    pub fn known(&self, name: &str, value: impl Fn(&str) -> Option<String>) -> Option<String> {
        let row = self.rows.iter().find(|row| row.name == name);
        let shown = row.is_none_or(|row| row.fitting(&value));
        shown.then(|| value(name)).flatten()
    }

    pub fn shows(&self, page: &str) -> bool {
        self.rows.iter().any(|row| row.page == page)
            || self.lists.iter().any(|list| list.page == page)
    }

    fn sorted(self) -> Settings {
        let all: Vec<Part> = pages::all().flat_map(|page| self.parts(page.id)).collect();
        let mut sorted = Settings::default();
        for part in all {
            match part {
                Part::Row(row) => sorted.rows.push(row.clone()),
                Part::List(list) => sorted.lists.push(list.clone()),
            }
        }
        sorted
    }
}

pub fn load() -> Settings {
    let mut settings = Settings::default();
    for (name, (place, text)) in files() {
        match text.parse::<Table>() {
            Ok(table) => settings.take(&name, &place, table),
            Err(error) => log::warn(format_args!("{place} is left out: {error}")),
        }
    }
    settings.sorted()
}
