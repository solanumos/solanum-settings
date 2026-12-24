use std::io::{self, Read};
use std::path::Path;

use solanum_common::fs;
use solanum_common::words::t;

use crate::english::{self, Pair};

pub const ZONES: &str = "/usr/share/zoneinfo";
pub const LOCALTIME: &str = "/etc/localtime";
pub const TIMEZONE: &str = "/etc/timezone";
pub const KEYBOARD: &str = "/etc/default/keyboard";
pub const RULES: &str = "/usr/share/X11/xkb/rules/base.lst";
pub const ZONE: &str = "[A-Za-z0-9_+-]+(/[A-Za-z0-9_+-]+){0,2}";
pub const LAYOUTS: &str = "[a-z0-9_-]+(,[a-z0-9_-]+){0,3}";
pub const VARIANTS: &str = "[a-z0-9_-]*(,[a-z0-9_-]*){0,3}";
const LAYOUT: &str = "XKBLAYOUT";
const VARIANT: &str = "XKBVARIANT";
const OPTIONS: &str = "XKBOPTIONS";
const PICKED: &str = "# Picked in Settings";
const EMPTY: &str = "custom";
pub const SWITCHES: &str = "grp:";
pub const SWITCH: &str = "grp:alt_shift_toggle";
const MOST: u64 = 4 * 1024 * 1024;

pub fn zone() -> Result<String, String> {
    let target = std::fs::read_link(LOCALTIME)
        .map_err(|error| t("The time zone can't be read: %s", &[&error]))?;
    let target = target.to_string_lossy();
    match target.split_once("zoneinfo/") {
        Some((_, zone)) => Ok(zone.to_string()),
        None => Err(t("%s doesn't name a time zone", &[&LOCALTIME])),
    }
}

pub fn zone_ok(zone: &str) -> Result<(), String> {
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_+-".contains(&byte))
    };
    let mut start = [0; 4];
    let tzif = zone.split('/').all(plain)
        && std::fs::File::open(Path::new(ZONES).join(zone))
            .and_then(|mut file| file.read_exact(&mut start))
            .is_ok()
        && &start == b"TZif";
    if tzif {
        Ok(())
    } else {
        Err(t("%s isn't a time zone", &[&zone]))
    }
}

pub fn write_zone(zone: &str) -> Result<(), String> {
    zone_ok(zone)?;
    let failed = |error: io::Error| t("The time zone couldn't be changed: %s", &[&error]);
    fs::link(&Path::new(ZONES).join(zone), Path::new(LOCALTIME)).map_err(failed)?;
    if Path::new(TIMEZONE).is_file() {
        fs::install(Path::new(TIMEZONE), format!("{zone}\n").as_bytes(), 0o644).map_err(failed)?;
    }
    Ok(())
}

fn listed(section: &str) -> Vec<(String, String)> {
    let text = fs::read_text(Path::new(RULES), MOST).unwrap_or_default();
    let mut inside = false;
    let mut found = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("! ") {
            inside = name.trim() == section;
        } else if let Some((name, rest)) = line.trim().split_once(char::is_whitespace) {
            if inside {
                found.push((name.to_string(), rest.trim().to_string()));
            }
        }
    }
    found
}

pub fn keyboard(key: &str) -> Result<String, String> {
    let text = match fs::read_text(Path::new(KEYBOARD), MOST) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(t("%s can't be read: %s", &[&KEYBOARD, &error])),
    };
    let value = text.lines().rev().find_map(|line| {
        let value = line.trim().strip_prefix(key)?.strip_prefix('=')?;
        Some(value.trim().trim_matches(['"', '\'']).to_string())
    });
    Ok(value.unwrap_or_default())
}

pub fn picked() -> Result<Vec<Pair>, String> {
    let pairs = english::paired(&keyboard(LAYOUT)?, &keyboard(VARIANT)?);
    Ok(english::picked(&pairs, &keyboard(PICKED)?))
}

pub fn shown() -> Result<(String, String), String> {
    let file = (keyboard(LAYOUT)?, keyboard(VARIANT)?);
    let picked = picked()?;
    match english::paired(&file.0, &file.1) == picked {
        true => Ok(file),
        false => Ok(english::joined(&picked)),
    }
}

pub fn layouts_ok(layouts: &str) -> Result<(), String> {
    let known = listed("layout");
    for layout in layouts.split(',') {
        if !known.iter().any(|(name, _)| name == layout) {
            return Err(t("%s isn't a keyboard layout", &[&layout]));
        }
    }
    Ok(())
}

pub fn variants_ok(variants: &str, layouts: &str) -> Result<(), String> {
    let known = listed("variant");
    let mut layouts = layouts.split(',');
    for variant in variants.split(',') {
        let layout = layouts.next().unwrap_or_default();
        let ours = |(name, rest): &(String, String)| {
            name == variant && rest.split(':').next() == Some(layout)
        };
        if !variant.is_empty() && !known.iter().any(ours) {
            return Err(t(
                "%s isn't a variant of the %s layout",
                &[&variant, &layout],
            ));
        }
    }
    Ok(())
}

fn write_keyboard(values: &[(&str, &str)]) -> Result<(), String> {
    let failed = |error: io::Error| t("%s couldn't be changed: %s", &[&KEYBOARD, &error]);
    let text = match fs::read_text(Path::new(KEYBOARD), MOST) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(failed(error)),
    };
    let new: Vec<String> = values
        .iter()
        .map(|(key, value)| format!("{key}=\"{value}\""))
        .collect();
    let ours = |line: &str| {
        values.iter().position(|(key, _)| {
            line.trim()
                .strip_prefix(key)
                .is_some_and(|rest| rest.starts_with('='))
        })
    };
    let mut lines: Vec<&str> = Vec::new();
    let mut kept = vec![false; values.len()];
    for line in text.lines() {
        match ours(line) {
            None => lines.push(line),
            Some(at) if !kept[at] => {
                lines.push(&new[at]);
                kept[at] = true;
            }
            Some(_) => {}
        }
    }
    for (line, done) in new.iter().zip(&kept) {
        if !done {
            lines.push(line);
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    fs::install(Path::new(KEYBOARD), text.as_bytes(), 0o644).map_err(failed)
}

fn switched(options: &str, several: bool) -> String {
    let options = options.split(',').filter(|option| !option.is_empty());
    let mut options: Vec<&str> = options.collect();
    if !several {
        options.retain(|option| *option != SWITCH);
    } else if !options.iter().any(|option| option.starts_with(SWITCHES)) {
        options.push(SWITCH);
    }
    options.join(",")
}

pub fn write_layouts(layouts: &str, variants: Option<&str>) -> Result<(), String> {
    layouts_ok(layouts)?;
    if let Some(variants) = variants {
        variants_ok(variants, layouts)?;
    }
    let (_, before) = shown()?;
    let same = variants_ok(&before, layouts).map_or("", |()| before.as_str());
    let variants = variants.unwrap_or(same);
    let picked = english::paired(layouts, variants);
    let pairs = english::first(&picked, &english::types);
    let kept = english::kept(&picked, &pairs);
    let (layouts, variants) = match pairs == picked {
        true => (layouts.to_string(), variants.to_string()),
        false => english::joined(&pairs),
    };
    let options = switched(&keyboard(OPTIONS)?, pairs.len() > 1);
    let mut values = vec![
        (LAYOUT, layouts.as_str()),
        (VARIANT, variants.as_str()),
        (OPTIONS, options.as_str()),
    ];
    if !kept.is_empty() || !keyboard(PICKED)?.is_empty() {
        values.push((PICKED, kept.as_str()));
    }
    write_keyboard(&values)
}

pub fn layouts() -> Vec<(String, String)> {
    let mut found = listed("layout");
    found.retain(|(name, _)| name != EMPTY);
    found.sort_by_key(|(_, label)| label.to_lowercase());
    found
}

pub fn variants(layout: &str) -> Vec<(String, String)> {
    let ours = |(name, label): (String, String)| {
        let (of, label) = label.split_once(':')?;
        (of == layout).then(|| (name, label.trim().to_string()))
    };
    let mut found: Vec<(String, String)> = listed("variant").into_iter().filter_map(ours).collect();
    found.sort_by_key(|(_, label)| label.to_lowercase());
    found
}
