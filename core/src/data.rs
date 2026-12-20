use std::collections::BTreeMap;
use std::path::PathBuf;

use solanum_common::paths;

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
