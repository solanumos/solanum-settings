use std::io;

use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::live;

pub const FILE: &str = "notifications/00-settings.conf";
pub const SOUND: &str = "/usr/lib/solanum/notification-sound";
const SCRIPT: &str = "script";
const KEYS: [&str; 9] = [
    APP,
    "enabled",
    "fullscreen",
    "history_ignore",
    "origin",
    "override_dbus_timeout",
    "set_category",
    "skip_display",
    "timeout",
];
const RULE: &str = "app ";
const APP: &str = "appname";
const SPECIAL: &str = r"\.^$*+?()[]{}|";
const MOST: u64 = 256 * 1024;

pub type Entry = (String, String);

#[derive(Clone, Debug)]
struct Section {
    name: String,
    entries: Vec<Entry>,
}

#[derive(Clone, Debug, Default)]
pub struct Ours {
    sections: Vec<Section>,
}

fn pattern(app: &str) -> String {
    let mut text = String::from("\"^");
    for letter in app.chars() {
        match letter {
            '"' => text.push('.'),
            letter => {
                if SPECIAL.contains(letter) {
                    text.push('\\');
                }
                text.push(letter);
            }
        }
    }
    text + "$\""
}

fn plain(pattern: &str) -> Option<String> {
    let text = pattern.strip_prefix("\"^")?.strip_suffix("$\"")?;
    let mut letters = text.chars();
    let mut app = String::new();
    while let Some(letter) = letters.next() {
        app.push(match letter {
            '\\' => letters.next()?,
            '.' => '"',
            letter => letter,
        });
    }
    Some(app)
}

fn parsed(text: &str) -> Ours {
    let mut sections: Vec<Section> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            sections.push(Section {
                name: name.to_string(),
                entries: Vec::new(),
            });
        } else if let (Some(section), Some((key, value))) =
            (sections.last_mut(), line.split_once('='))
        {
            let entry = (key.trim().to_string(), value.trim().to_string());
            section.entries.push(entry);
        }
    }
    Ours { sections }
}

pub fn as_settings_writes_it(text: &str) -> bool {
    let ours = parsed(text);
    let mut entries = ours.sections.iter().flat_map(|section| &section.entries);
    let known = entries.all(|(key, value)| match key.as_str() {
        SCRIPT => value == SOUND,
        key => KEYS.contains(&key),
    });
    known && ours.text() == text
}

impl Ours {
    pub fn read() -> Result<Ours, String> {
        match fs::read_text(&paths::yours(FILE), MOST) {
            Ok(text) => Ok(parsed(&text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Ours::default()),
            Err(error) => Err(t("%s can't be read: %s", &[&FILE, &error])),
        }
    }

    fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|section| section.name == name)
    }

    pub fn get(&self, name: &str, key: &str) -> Option<&str> {
        let mut entries = self.section(name)?.entries.iter();
        let (_, value) = entries.find(|(each, _)| each == key)?;
        Some(value)
    }

    pub fn put(&mut self, name: &str, key: &str, value: Option<&str>) {
        if self.section(name).is_none() {
            self.sections.push(Section {
                name: name.to_string(),
                entries: Vec::new(),
            });
        }
        let section = self
            .sections
            .iter_mut()
            .find(|section| section.name == name);
        if let Some(section) = section {
            section.entries.retain(|(each, _)| each != key);
            let entry = value.map(|value| (key.to_string(), value.to_string()));
            section.entries.extend(entry);
        }
        self.sections.retain(|section| !section.entries.is_empty());
    }

    pub fn apps(&self) -> Vec<(String, &[Entry])> {
        let rules = self
            .sections
            .iter()
            .filter(|section| section.name.starts_with(RULE));
        let app = |section: &'_ Section| {
            let (_, value) = section.entries.iter().find(|(key, _)| key == APP)?;
            plain(value)
        };
        rules
            .filter_map(|section| Some((app(section)?, section.entries.as_slice())))
            .collect()
    }

    pub fn rule(&mut self, app: &str, entries: &[(&str, &str)]) {
        let wanted = pattern(app);
        let ours = |section: &Section| {
            section.name.starts_with(RULE)
                && section
                    .entries
                    .iter()
                    .any(|(key, value)| key == APP && *value == wanted)
        };
        self.sections.retain(|section| !ours(section));
        if entries.is_empty() {
            return;
        }
        let mut names = (1..).map(|number| format!("{RULE}{number}"));
        let name = names.find(|name| self.section(name).is_none());
        let pairs = entries
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()));
        self.sections.push(Section {
            name: name.unwrap_or_default(),
            entries: std::iter::once((APP.to_string(), wanted))
                .chain(pairs)
                .collect(),
        });
    }

    fn text(&self) -> String {
        let section = |section: &Section| {
            let entries = section.entries.iter();
            let lines: Vec<String> = entries
                .map(|(key, value)| format!("    {key} = {value}\n"))
                .collect();
            format!("[{}]\n{}", section.name, lines.concat())
        };
        let sections: Vec<String> = self.sections.iter().map(section).collect();
        sections.join("\n")
    }

    pub fn save(&self) -> Result<(), String> {
        let path = paths::yours(FILE);
        let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        folder
            .and_then(|()| fs::write(&path, self.text().as_bytes()))
            .map_err(|error| t("%s couldn't be changed: %s", &[&FILE, &error]))?;
        live::saved(live::reload("notifications"))
    }
}
