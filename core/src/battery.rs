use std::io;
use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::words::t;

pub const LIMITS: &str = "(5[0-9]|[6-9][0-9]|100)";
const SUPPLIES: &str = "/sys/class/power_supply";
const RULES: &str = "/etc/udev/rules.d/90-solanum-battery.rules";
const END: &str = "charge_control_end_threshold";
const START: &str = "charge_control_start_threshold";
const FULL: u8 = 100;
const LOWEST: u8 = 50;
const USUAL: u8 = 80;
const ROOM: u8 = 5;
const MOST: u64 = 64;

fn batteries() -> Vec<PathBuf> {
    let entries = std::fs::read_dir(SUPPLIES).into_iter().flatten().flatten();
    let named = entries.filter(|entry| entry.file_name().to_string_lossy().starts_with("BAT"));
    let mut found: Vec<PathBuf> = named.map(|entry| entry.path()).collect();
    found.retain(|folder| folder.join(END).is_file());
    found.sort();
    found
}

pub fn limited() -> bool {
    !batteries().is_empty()
}

fn none() -> String {
    t("This computer has no battery with a charge limit", &[])
}

pub fn limit() -> Result<String, String> {
    let first = batteries().into_iter().next().ok_or_else(none)?;
    let file = first.join(END);
    let text = fs::read_text(&file, MOST)
        .map_err(|error| t("%s can't be read: %s", &[&file.display(), &error]))?;
    Ok(text.trim().to_string())
}

pub fn limit_ok(limit: &str) -> Result<(), String> {
    let number = limit.parse::<u8>().ok();
    if number.is_none_or(|number| !(LOWEST..=FULL).contains(&number)) {
        return Err(t("The charge limit is a number from 50 to 100", &[]));
    }
    if limited() { Ok(()) } else { Err(none()) }
}

fn writes(folder: &Path, limit: u8) -> Vec<(&'static str, u8)> {
    if !folder.join(START).is_file() {
        return vec![(END, limit)];
    }
    let mut writes = vec![(START, 0), (END, limit)];
    if limit < FULL {
        writes.push((START, limit - ROOM));
    }
    writes
}

fn rules(folders: &[PathBuf], limit: u8) -> String {
    let mut rules = String::new();
    for folder in folders {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        let mut parts = vec![
            "ACTION==\"add|change\"".to_string(),
            "SUBSYSTEM==\"power_supply\"".to_string(),
            format!("KERNEL==\"{name}\""),
            format!("ATTR{{{END}}}!=\"{limit}\""),
        ];
        let set = writes(folder, limit).into_iter();
        parts.extend(set.map(|(file, value)| format!("ATTR{{{file}}}=\"{value}\"")));
        rules.push_str(&parts.join(", "));
        rules.push('\n');
    }
    rules
}

pub fn write_limit(limit: &str) -> Result<(), String> {
    limit_ok(limit)?;
    let limit: u8 = limit.parse().unwrap_or(FULL);
    let folders = batteries();
    for folder in &folders {
        for (file, value) in writes(folder, limit) {
            let file = folder.join(file);
            std::fs::write(&file, value.to_string()).map_err(|error| {
                match error.raw_os_error() == Some(libc::EINVAL) && value != USUAL {
                    true => t("This computer doesn't take that limit. Try 80%%", &[]),
                    false => t("%s couldn't be changed: %s", &[&file.display(), &error]),
                }
            })?;
        }
    }
    let kept = if limit < FULL {
        fs::install(Path::new(RULES), rules(&folders, limit).as_bytes(), 0o644)
    } else {
        match std::fs::remove_file(RULES) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    };
    kept.map_err(|error| t("%s couldn't be changed: %s", &[&RULES, &error]))
}
