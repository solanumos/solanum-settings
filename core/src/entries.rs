use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::data;
use crate::here::on_path;

pub const HEAD: &str = "[Desktop Entry]";
const END: &str = ".desktop";
const EXEC: &str = "Exec";
const ON_BUS: &str = "DBusActivatable";
const FLATPAK: &str = "/var/lib/flatpak/exports/share/applications";
const DEEPEST: usize = 3;
const MOST: u64 = 256 * 1024;

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub text: String,
    values: BTreeMap<String, String>,
}

fn files(folder: &Path, before: &str, depth: usize, found: &mut BTreeMap<String, PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        let name = name.to_string_lossy();
        if path.is_dir() {
            if depth < DEEPEST {
                files(&path, &format!("{before}{name}-"), depth + 1, found);
            }
        } else if let Some(id) = name.strip_suffix(END) {
            found.entry(format!("{before}{id}")).or_insert(path);
        }
    }
}

pub fn listed(folders: &[PathBuf]) -> Vec<Entry> {
    let mut found = BTreeMap::new();
    for folder in folders {
        files(folder, "", 0, &mut found);
    }
    let entry = |(id, path): (String, PathBuf)| {
        let text = fs::read_text(&path, MOST).ok()?;
        let values = data::section(&text, HEAD).into_iter();
        let values = values.map(|(key, value)| (key.to_string(), value.to_string()));
        Some(Entry {
            id,
            values: values.collect(),
            text,
        })
    };
    found.into_iter().filter_map(entry).collect()
}

pub fn yours() -> PathBuf {
    let mut folders = data::folders("applications").into_iter();
    folders.next().unwrap_or_default()
}

pub fn others() -> Vec<PathBuf> {
    let own = paths::home().join(".local/share/flatpak/exports/share/applications");
    let mut folders = vec![own, PathBuf::from(FLATPAK)];
    folders.extend(data::folders("applications").into_iter().skip(1));
    folders
}

pub fn own(id: &str) -> PathBuf {
    yours().join(format!("{id}{END}"))
}

pub fn marked(mark: &str) -> Vec<Entry> {
    let mut found = listed(&[yours()]);
    found.retain(|entry| !entry.value(mark).is_empty());
    found
}

pub fn untouched() -> Vec<Entry> {
    let mut found = listed(&others());
    found.retain(|entry| entry.shown() && !own(&entry.id).exists());
    found
}

pub fn keep_own(id: &str, text: &str) -> Result<(), String> {
    let path = own(id);
    std::fs::create_dir_all(yours())
        .and_then(|()| fs::write(&path, text.as_bytes()))
        .map_err(|error| t("%s couldn't be changed: %s", &[&path.display(), &error]))
}

pub fn drop_own(id: &str, mark: &str) -> Result<(), String> {
    if !marked(mark).iter().any(|entry| entry.id == id) {
        return Err(t("%s isn't on this list any more", &[&id]));
    }
    let path = own(id);
    std::fs::remove_file(&path)
        .map_err(|error| t("%s couldn't be changed: %s", &[&path.display(), &error]))
}

pub fn installed() -> Vec<Entry> {
    let mut folders = vec![yours()];
    folders.extend(others());
    listed(&folders)
}

pub fn desktop(names: &str) -> bool {
    let here = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let here = if here.is_empty() { "sway" } else { &here };
    let mut here = here.split(':');
    here.any(|here| names.split(';').any(|name| name.eq_ignore_ascii_case(here)))
}

impl Entry {
    pub fn value(&self, key: &str) -> &str {
        self.values.get(key).map_or("", String::as_str)
    }

    pub fn is(&self, key: &str) -> bool {
        self.value(key).eq_ignore_ascii_case("true")
    }

    pub fn name(&self) -> String {
        let names = data::languages()
            .into_iter()
            .map(|name| format!("Name[{name}]"));
        let mut names = names.chain(["Name".to_string()]);
        let name = names.find(|name| !self.value(name).is_empty());
        name.map_or_else(|| self.id.clone(), |name| self.value(&name).to_string())
    }

    pub fn runs(&self) -> bool {
        let tried = self.value("TryExec");
        let application = ["", "Application"].contains(&self.value("Type"));
        application && !self.value("Exec").is_empty() && (tried.is_empty() || on_path(tried))
    }

    pub fn fits(&self) -> bool {
        let (only, never) = (self.value("OnlyShowIn"), self.value("NotShowIn"));
        (only.is_empty() || desktop(only)) && (never.is_empty() || !desktop(never))
    }

    pub fn shown(&self) -> bool {
        self.runs() && self.fits() && !self.is("NoDisplay") && !self.is("Hidden")
    }

    pub fn run_with(&self, words: &str, marks: &[(&str, &str)]) -> String {
        let changed = |key: &str, value: &str| match key {
            EXEC => Some(format!("{EXEC}=env {words} {}", value.trim_start())),
            ON_BUS => Some(format!("{ON_BUS}=false")),
            _ => None,
        };
        let line = |line: &str| {
            if line.trim() == HEAD {
                let marks = marks.iter().map(|(key, value)| format!("\n{key}={value}"));
                return format!("{HEAD}{}", marks.collect::<String>());
            }
            let pair = line.split_once('=');
            let changed = pair.and_then(|(key, value)| changed(key.trim(), value));
            changed.unwrap_or_else(|| line.to_string())
        };
        let lines: Vec<String> = self.text.lines().map(line).collect();
        lines.join("\n") + "\n"
    }

    pub fn with(&self, changes: &[(&str, &str)]) -> String {
        let mut lines: Vec<String> = Vec::new();
        let mut inside = false;
        for line in self.text.lines() {
            if line.trim().starts_with('[') {
                inside = line.trim() == HEAD;
                lines.push(line.to_string());
                if inside {
                    lines.extend(changes.iter().map(|(key, value)| format!("{key}={value}")));
                }
                continue;
            }
            let key = line.split('=').next().unwrap_or_default().trim();
            if !inside || !changes.iter().any(|(each, _)| *each == key) {
                lines.push(line.to_string());
            }
        }
        lines.join("\n") + "\n"
    }
}

pub fn labels(entries: &[Entry]) -> Vec<(String, String)> {
    let names: Vec<String> = entries.iter().map(Entry::name).collect();
    let twice = |name: &String| names.iter().filter(|each| *each == name).count() > 1;
    let label = |(entry, name): (&Entry, &String)| {
        let label = match twice(name) {
            true => format!("{name} ({})", entry.id),
            false => name.clone(),
        };
        (entry.id.clone(), label)
    };
    let mut labels: Vec<_> = entries.iter().zip(&names).map(label).collect();
    labels.sort_by_key(|(_, label)| label.to_lowercase());
    labels
}
