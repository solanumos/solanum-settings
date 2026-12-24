use solanum_common::paths;
use solanum_common::run::Limit;
use solanum_common::sway::Sway;
use solanum_common::words::t;

use crate::desktop;
use crate::pages::mouse;
use crate::row::{Keep, Row};

const NOBODY: &str = "No matching node";
const POINTERS: &str = "input type:pointer ";

fn lines(row: &Row, value: &str, put: &str) -> Vec<String> {
    let own = match row.keep() {
        Keep::Line { line, .. } => line,
        _ => "",
    };
    let chosen = row.choices.iter().filter(|choice| choice.value == value);
    own.lines()
        .chain(row.live.iter().map(String::as_str))
        .chain(chosen.flat_map(|choice| choice.live.iter().map(String::as_str)))
        .map(|line| line.replace("%s", put))
        .collect()
}

pub fn reload(name: &str) -> Result<(), String> {
    let path = paths::reload_d().join(name);
    if !path.is_file() {
        return Ok(());
    }
    let output = Limit::secs(60)
        .capture(&path.to_string_lossy(), &[] as &[&str])
        .map_err(|error| t("reload.d/%s didn't run: %s", &[&name, &error]))?;
    if output.ok() {
        Ok(())
    } else {
        Err(t("reload.d/%s failed: %s", &[&name, &output.errors()]))
    }
}

pub fn saved(done: Result<(), String>) -> Result<(), String> {
    let words = "Saved for the next login, but it didn't take effect now: %s";
    done.map_err(|why| t(words, &[&why]))
}

pub fn after(row: &Row, value: &str, put: &str) -> Result<(), String> {
    saved(apply(row, value, put))
}

fn kept(name: &str) -> bool {
    let file = format!("settings/{name}.conf");
    paths::runtime().join(file).exists()
}

fn apply(row: &Row, value: &str, put: &str) -> Result<(), String> {
    let mut lines = lines(row, value, put);
    if lines.is_empty() {
        let due = |name: &&String| in_sway() || kept(name);
        let mut due = row.reload.iter().filter(due);
        return due.try_for_each(|name| reload(name));
    }
    if lines.iter().any(|line| line.starts_with(POINTERS)) {
        lines.extend(mouse::own_lines());
    }
    now(&lines)
}

pub fn in_sway() -> bool {
    std::env::var_os("SWAYSOCK").is_some()
}

pub fn now(lines: &[String]) -> Result<(), String> {
    if lines.is_empty() || !in_sway() {
        return Ok(());
    }
    let mut sway = Sway::connect().map_err(|error| desktop::unreached(&error))?;
    for line in lines {
        let Err(error) = sway.run(line) else {
            continue;
        };
        let error = error.to_string();
        if !(line.starts_with('[') && error.contains(NOBODY)) {
            return Err(t("Sway refused %s: %s", &[line, &error]));
        }
    }
    Ok(())
}
