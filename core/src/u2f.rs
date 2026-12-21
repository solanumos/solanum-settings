use std::io;
use std::path::Path;

use solanum_common::fs;
use solanum_common::words::t;

pub const ADD: &str = "key-add";
pub const REMOVE: &str = "key-remove";
pub const KEYS: &str =
    "[A-Za-z0-9+/=_-]{1,1000},[A-Za-z0-9+/=_-]{1,1000},[A-Za-z0-9]{1,16},[+a-z]{0,40}";
pub const FILE: &str = "/etc/solanum/u2f_keys";
const MOST: u64 = 4 << 20;

fn read(file: &Path) -> Result<String, String> {
    match fs::read_text(file, MOST) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(t("%s couldn't be read: %s", &[&file.display(), &error])),
    }
}

fn split(text: &str, login: &str) -> (Vec<String>, Vec<String>) {
    let (mut lines, mut keys) = (Vec::new(), Vec::new());
    for line in text.lines() {
        match line.split_once(':') {
            Some((name, theirs)) if name == login => {
                let theirs = theirs.split(':').filter(|key| !key.is_empty());
                keys.extend(theirs.map(str::to_string));
            }
            _ => lines.push(line.to_string()),
        }
    }
    (lines, keys)
}

fn save(file: &Path, lines: &[String]) -> Result<(), String> {
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    let folder = file.parent().map_or(Ok(()), std::fs::create_dir_all);
    let done = folder.and_then(|()| fs::install(file, text.as_bytes(), 0o644));
    done.map_err(|error| t("%s couldn't be changed: %s", &[&file.display(), &error]))
}

pub fn add(login: &str, key: &str) -> Result<(), String> {
    let file = Path::new(FILE);
    let (mut lines, mut keys) = split(&read(file)?, login);
    if keys.iter().any(|kept| kept == key) {
        return Err(t("That security key is added already", &[]));
    }
    keys.push(key.to_string());
    lines.push(format!("{login}:{}", keys.join(":")));
    save(file, &lines)
}

pub fn remove(login: &str) -> Result<(), String> {
    remove_from(Path::new(FILE), login)
}

pub fn remove_from(file: &Path, login: &str) -> Result<(), String> {
    let (lines, keys) = split(&read(file)?, login);
    if keys.is_empty() {
        return Ok(());
    }
    save(file, &lines)
}
