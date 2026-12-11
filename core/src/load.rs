use std::collections::BTreeMap;

use serde::Deserialize;
use solanum_common::{fs, log};

use crate::check::named;
use crate::pages;
use crate::row::Row;

pub const FOLDER: &str = "/usr/share/solanum/settings.d";
const MOST: u64 = 1024 * 1024;
const OWN: &[(&str, &str)] = &[
    ("audio", include_str!("../rows/audio.toml")),
    ("bar", include_str!("../rows/bar.toml")),
    ("desktop", include_str!("../rows/desktop.toml")),
    ("idle", include_str!("../rows/idle.toml")),
    ("notifications", include_str!("../rows/notifications.toml")),
    ("settings", include_str!("../rows/settings.toml")),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    row: Vec<Row>,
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

fn sorted(rows: Vec<Row>) -> Vec<Row> {
    let keys: Vec<(usize, usize)> = rows
        .iter()
        .map(|row| {
            let same = |other: &Row| other.page == row.page && other.section == row.section;
            (
                pages::order(&row.page),
                rows.iter().position(same).unwrap_or(0),
            )
        })
        .collect();
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&at| (keys[at], at));
    let mut rows: Vec<Option<Row>> = rows.into_iter().map(Some).collect();
    order.into_iter().filter_map(|at| rows[at].take()).collect()
}

pub fn load() -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for (name, (place, text)) in files() {
        let file: File = match toml::from_str(&text) {
            Ok(file) => file,
            Err(error) => {
                log::warn(format_args!("{place} is left out: {error}"));
                continue;
            }
        };
        for mut row in file.row {
            row.settle();
            if let Err(why) = row.check() {
                log::warn(format_args!("{place}: {why}, so the row is left out"));
                continue;
            }
            if rows.iter().any(|other| other.name == row.name) {
                log::warn(format_args!(
                    "{place}: {} is left out: another file has a row of that name",
                    row.name
                ));
                continue;
            }
            row.from = name.clone();
            rows.push(row);
        }
    }
    sorted(rows)
}
