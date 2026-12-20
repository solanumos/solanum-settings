use std::io;
use std::path::Path;

use solanum_common::words::t;
use solanum_common::{fs, paths};

const MOST: u64 = 256 * 1024;

fn parts(line: &str) -> (&str, &str) {
    line.split_once("%s").unwrap_or((line, ""))
}

fn ours(each: &str, line: &str) -> Option<String> {
    let (before, after) = parts(line);
    let value = each.strip_prefix(before)?.strip_suffix(after)?;
    Some(value.to_string())
}

fn last(path: &Path, lines: &str) -> Option<String> {
    let text = fs::read_text(path, MOST).ok()?;
    let line = lines.lines().next()?;
    text.lines().rev().find_map(|each| ours(each, line))
}

pub fn value(file: &str, lines: &str) -> Option<String> {
    last(&paths::yours(file), lines)
}

pub fn shipped(lines: &str) -> Option<String> {
    let entries = std::fs::read_dir(paths::sway_d()).ok()?;
    let mut files: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    files.sort();
    files.iter().rev().find_map(|path| last(path, lines))
}

pub fn set(file: &str, own: &str, value: &str) -> Result<(), String> {
    let path = paths::yours(file);
    let failed = |error: io::Error| t("%s couldn't be changed: %s", &[&path.display(), &error]);
    let text = match fs::read_text(&path, MOST) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(failed(error)),
    };
    let mut lines: Vec<&str> = text
        .lines()
        .filter(|each| own.lines().all(|line| ours(each, line).is_none()))
        .collect();
    let new = own.replace("%s", value);
    lines.extend(new.lines());
    let mut text = lines.join("\n");
    text.push('\n');
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    fs::write(&path, text.as_bytes()).map_err(failed)
}
