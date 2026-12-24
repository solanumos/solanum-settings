use std::collections::BTreeMap;
use std::path::PathBuf;

use solanum_common::paths;

pub fn config() -> PathBuf {
    let own = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let own = own.filter(|path| path.is_absolute());
    own.unwrap_or_else(|| paths::home().join(".config"))
}

pub fn folders(name: &str) -> Vec<PathBuf> {
    let home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| paths::home().join(".local/share"));
    let dirs = std::env::var_os("XDG_DATA_DIRS").filter(|dirs| !dirs.is_empty());
    let dirs = dirs.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut folders = vec![home];
    folders.extend(std::env::split_paths(&dirs).filter(|path| path.is_absolute()));
    folders.iter().map(|folder| folder.join(name)).collect()
}

pub fn section<'a>(text: &'a str, title: &str) -> BTreeMap<&'a str, &'a str> {
    let mut found = BTreeMap::new();
    let lines = text.lines().map(str::trim);
    let lines = lines.skip_while(|line| *line != title).skip(1);
    for line in lines.take_while(|line| !line.starts_with('[')) {
        if let Some((key, value)) = line.split_once('=') {
            found.entry(key.trim()).or_insert(value.trim());
        }
    }
    found
}

pub fn languages() -> Vec<String> {
    let names = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter();
    let mut set = names.filter_map(|name| std::env::var(name).ok());
    let locale = set.find(|value| !value.is_empty()).unwrap_or_default();
    let locale = locale.split(['.', '@']).next().unwrap_or_default();
    let short = locale.split('_').next().unwrap_or_default();
    [locale, short].map(str::to_string).to_vec()
}
