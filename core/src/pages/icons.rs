use std::path::{Path, PathBuf};

use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::here::on_path;
use crate::own::Own;
use crate::pages::appearance::INTERFACE;
use crate::{data, lines, live, outside};

const MOST: u64 = 4 << 20;
const NOT_SETS: [&str; 3] = ["default", "hicolor", "locolor"];
const ICONS: &str = "icon-theme";
const FILE: &str = "sway/cursor.conf";
const ENV: &str = "env.d/cursor.sh";
const LINE: &str = "seat * xcursor_theme %s";
const TELL: &str = "exec dbus-update-activation-environment --systemd XCURSOR_THEME XCURSOR_SIZE";

pub const ROWS: &[Own] = &[
    Own {
        name: "appearance.icons",
        here: || on_path("gsettings"),
        get: || outside::gsettings(INTERFACE, ICONS),
        set: |name| outside::set_words(INTERFACE, ICONS, name),
        choices: Some(icons),
    },
    Own {
        name: "appearance.cursor",
        here: || shown().is_ok(),
        get: || shown().map(|(name, _)| name),
        set: |name| point(name, &shown()?.1),
        choices: Some(cursors),
    },
    Own {
        name: "appearance.cursor-size",
        here: || shown().is_ok(),
        get: || shown().map(|(_, size)| size),
        set: |size| point(&shown()?.0, size),
        choices: None,
    },
    Own {
        name: "accessibility.pointer-size",
        here: || shown().is_ok(),
        get: || shown().map(|(_, size)| size),
        set: |size| point(&shown()?.0, size),
        choices: None,
    },
];

fn plain(name: &str) -> bool {
    !NOT_SETS.contains(&name)
        && name.starts_with(|first: char| first.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

fn index(folder: &Path) -> String {
    fs::read_text(&folder.join("index.theme"), MOST).unwrap_or_default()
}

fn has_icons(folder: &Path) -> bool {
    let text = index(folder);
    let found = data::section(&text, "[Icon Theme]");
    let hidden = found.get("Hidden").is_some_and(|hidden| *hidden == "true");
    found.get("Directories").is_some_and(|all| !all.is_empty()) && !hidden
}

fn has_cursors(folder: &Path) -> bool {
    folder.join("cursors").is_dir()
}

fn named(folder: &Path, name: &str) -> String {
    let text = index(folder);
    let found = data::section(&text, "[Icon Theme]");
    let label = found.get("Name").copied().unwrap_or_default();
    let label = if label.is_empty() { name } else { label };
    label.replace(['-', '_'], " ")
}

fn folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = data::folders("icons");
    folders.insert(1, paths::home().join(".icons"));
    folders
}

pub fn told(name: &str) -> String {
    let mut own = folders().into_iter().map(|folder| folder.join(name));
    let own = own.find(|own| plain(name) && own.is_dir());
    own.map_or_else(|| name.to_string(), |own| named(&own, name))
}

fn sets(has: fn(&Path) -> bool) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for folder in folders() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let known = found.iter().any(|(known, _)| *known == name);
            if plain(&name) && !known && has(&entry.path()) {
                let label = named(&entry.path(), &name);
                found.push((name, label));
            }
        }
    }
    let labels: Vec<String> = found.iter().map(|(_, label)| label.clone()).collect();
    for (name, label) in &mut found {
        if labels.iter().filter(|other| *other == label).count() > 1 {
            label.clone_from(name);
        }
    }
    found.sort_by_key(|(_, label)| label.to_lowercase());
    found
}

fn with(mut found: Vec<(String, String)>, now: String) -> Vec<(String, String)> {
    if !now.is_empty() && !found.iter().any(|(name, _)| *name == now) {
        found.push((now.clone(), now));
    }
    found
}

fn icons() -> Vec<(String, String)> {
    let now = outside::gsettings(INTERFACE, ICONS).unwrap_or_default();
    with(sets(has_icons), now)
}

fn cursors() -> Vec<(String, String)> {
    let now = shown().map(|(name, _)| name).unwrap_or_default();
    with(sets(has_cursors), now)
}

fn shown() -> Result<(String, String), String> {
    let line = lines::value(FILE, LINE).or_else(|| lines::shipped(LINE));
    let line = line.unwrap_or_default();
    let (name, size) = line
        .split_once(' ')
        .ok_or_else(|| t("Sway's files don't name a cursor", &[]))?;
    Ok((name.to_string(), size.to_string()))
}

fn point(name: &str, size: &str) -> Result<(), String> {
    let cursor = format!("{name} {size}");
    lines::set(FILE, LINE, &cursor)?;
    for (key, value) in [("XCURSOR_THEME", name), ("XCURSOR_SIZE", size)] {
        lines::set(ENV, &format!("{key}=%s"), value)?;
    }
    live::now(&[LINE.replace("%s", &cursor), TELL.to_string()])?;
    outside::set_words(INTERFACE, "cursor-theme", name)?;
    outside::set_gsettings(INTERFACE, "cursor-size", size)
}
