use solanum_common::paths;
use solanum_common::run::Limit;
use solanum_common::sway::Sway;
use solanum_common::words::t;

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

fn reload(row: &Row) -> Result<(), String> {
    for name in &row.reload {
        let path = paths::reload_d().join(name);
        if !path.is_file() {
            continue;
        }
        let output = Limit::secs(60)
            .capture(&path.to_string_lossy(), &[] as &[&str])
            .map_err(|error| t("reload.d/%s didn't run: %s", &[name, &error]))?;
        if !output.ok() {
            return Err(t("reload.d/%s failed: %s", &[name, &output.errors()]));
        }
    }
    Ok(())
}

pub fn saved(done: Result<(), String>) -> Result<(), String> {
    let words = "Saved for the next login, but it didn't take effect now: %s";
    done.map_err(|why| t(words, &[&why]))
}

pub fn after(row: &Row, value: &str, put: &str) -> Result<(), String> {
    saved(apply(row, value, put))
}

fn apply(row: &Row, value: &str, put: &str) -> Result<(), String> {
    let mut lines = lines(row, value, put);
    if lines.is_empty() && in_sway() {
        return reload(row);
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
    let mut sway = Sway::connect().map_err(|error| t("Sway can't be reached: %s", &[&error]))?;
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
