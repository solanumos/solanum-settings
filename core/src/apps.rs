use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use solanum_common::{fs, paths};

const MOST: u64 = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub name: String,
}

fn folders() -> Vec<PathBuf> {
    let home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| paths::home().join(".local/share"));
    let dirs = std::env::var_os("XDG_DATA_DIRS").filter(|dirs| !dirs.is_empty());
    let dirs = dirs.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut folders = vec![home];
    folders.extend(std::env::split_paths(&dirs).filter(|path| path.is_absolute()));
    folders
        .iter()
        .map(|folder| folder.join("applications"))
        .collect()
}

fn languages() -> Vec<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()));
    let locale = locale.unwrap_or_default();
    let locale = locale.split(['.', '@']).next().unwrap_or_default();
    let short = locale.split('_').next().unwrap_or_default();
    [locale, short]
        .iter()
        .map(|name| format!("Name[{name}]"))
        .collect()
}

fn read(path: &Path, names: &[String]) -> Option<String> {
    let text = fs::read_text(path, MOST).ok()?;
    let mut entry = BTreeMap::new();
    let lines = text.lines().map(str::trim);
    let lines = lines.skip_while(|line| *line != "[Desktop Entry]").skip(1);
    for line in lines.take_while(|line| !line.starts_with('[')) {
        if let Some((key, value)) = line.split_once('=') {
            entry.entry(key.trim()).or_insert(value.trim());
        }
    }
    let is = |key: &str, value: &str| entry.get(key) == Some(&value);
    if !is("Type", "Application") || is("NoDisplay", "true") || is("Hidden", "true") {
        return None;
    }
    let name = names.iter().find_map(|name| entry.get(name.as_str()));
    let name = name.or_else(|| entry.get("Name"))?;
    (!name.is_empty()).then(|| name.to_string())
}

pub fn all() -> Vec<App> {
    let names = languages();
    let mut found: BTreeMap<String, Option<String>> = BTreeMap::new();
    for folder in folders() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let file = entry.file_name();
            let id = file.to_str().and_then(|name| name.strip_suffix(".desktop"));
            let Some(id) = id.filter(|id| !id.contains([' ', '|'])) else {
                continue;
            };
            found
                .entry(id.to_string())
                .or_insert_with(|| read(&entry.path(), &names));
        }
    }
    let mut apps: Vec<App> = found
        .into_iter()
        .filter_map(|(id, name)| Some(App { id, name: name? }))
        .collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}
