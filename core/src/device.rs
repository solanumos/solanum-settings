use std::io;
use std::path::Path;

use solanum_common::fs;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;

pub const VERB: &str = "device.name";
pub const NAMES: &str = "[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?";
const STATIC: &str = "/etc/hostname";
const NOW: &str = "/proc/sys/kernel/hostname";
const HOSTS: &str = "/etc/hosts";
const LOCAL: &str = "localhost";
const OWN: &str = "127.0.1.1";
const PROGRAM: &str = "/usr/bin/hostnamectl";
const FIRMWARE: &str =
    "/sys/firmware/efi/efivars/OsIndicationsSupported-8be4df61-93ca-11d2-aa0d-00e098032b8c";
const ATTRIBUTES: usize = 4;
const SETTINGS: u8 = 1;
const LONGEST: usize = 63;
const MOST: u64 = 1 << 20;
const LISTS: u64 = 64 << 20;
const PATIENCE: u64 = 30;

pub fn here() -> bool {
    Path::new(PROGRAM).exists()
}

fn first(path: &str) -> io::Result<String> {
    let text = fs::read_text(Path::new(path), MOST)?;
    let lines = text.lines().map(str::trim);
    let named = |line: &&str| !line.is_empty() && !line.starts_with('#');
    Ok(lines
        .into_iter()
        .find(named)
        .unwrap_or_default()
        .to_string())
}

pub fn name() -> Result<String, String> {
    let kept = first(STATIC).unwrap_or_default();
    if !kept.is_empty() {
        return Ok(kept);
    }
    first(NOW).map_err(|error| t("The computer's name can't be read: %s", &[&error]))
}

pub fn name_ok(name: &str) -> Result<(), String> {
    let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    let ends = [name.bytes().next(), name.bytes().last()];
    let fine = name.len() <= LONGEST
        && ends.into_iter().all(|end| end.is_some_and(plain))
        && name.bytes().all(|byte| plain(byte) || byte == b'-')
        && name != LOCAL;
    if fine {
        return Ok(());
    }
    let words = "A computer's name takes small letters, digits and hyphens inside it, 63 at most, such as my-laptop";
    Err(t(words, &[]))
}

fn renamed(word: &str, old: &str, new: &str) -> String {
    let rest = word.strip_prefix(old).filter(|_| !old.is_empty());
    match rest {
        Some("") => new.to_string(),
        Some(rest) if rest.starts_with('.') => format!("{new}{rest}"),
        _ => word.to_string(),
    }
}

fn own_line(line: &str, old: &str, new: &str) -> Option<String> {
    let (words, comment) = match line.split_once('#') {
        Some((words, comment)) => (words, Some(comment)),
        None => (line, None),
    };
    let mut words = words.split_whitespace();
    if words.next() != Some(OWN) {
        return None;
    }
    let mut names: Vec<String> = words.map(|word| renamed(word, old, new)).collect();
    if !names.iter().any(|name| name == new) {
        names.push(new.to_string());
    }
    let line = format!("{OWN}\t{}", names.join(" "));
    Some(match comment {
        Some(comment) => format!("{line} #{comment}"),
        None => line,
    })
}

pub fn hosts_with(text: &str, old: &str, new: &str) -> String {
    let own = format!("{OWN}\t{new}");
    if text.trim().is_empty() {
        return format!("127.0.0.1\t{LOCAL}\n{own}\n");
    }
    let mut found = false;
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let changed = own_line(line, old, new);
        found |= changed.is_some();
        lines.push(changed.unwrap_or_else(|| line.to_string()));
    }
    if !found {
        lines.push(own);
    }
    format!("{}\n", lines.join("\n"))
}

fn hostnamectl(name: &str) -> Result<(), String> {
    let output = Limit::secs(PATIENCE)
        .capture(PROGRAM, &["hostname", name])
        .map_err(|error| t("%s didn't run: %s", &[&"hostnamectl", &error]))?;
    match output.ok() {
        true => Ok(()),
        false => Err(outside::why("hostnamectl", &output)),
    }
}

pub fn rename(new: &str) -> Result<(), String> {
    name_ok(new)?;
    let failed = |error: io::Error| t("%s couldn't be changed: %s", &[&HOSTS, &error]);
    let hosts = Path::new(HOSTS);
    let before = match fs::read(hosts, LISTS) {
        Ok(data) => Some(data),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(failed(error)),
    };
    let text = String::from_utf8(before.clone().unwrap_or_default())
        .map_err(|_| t("%s isn't UTF-8, so nothing changed", &[&HOSTS]))?;
    let after = hosts_with(&text, &name().unwrap_or_default(), new);
    fs::write(hosts, after.as_bytes()).map_err(failed)?;
    hostnamectl(new).map_err(|why| {
        let back = match &before {
            Some(data) => fs::write(hosts, data),
            None => std::fs::remove_file(hosts),
        };
        match back {
            Ok(()) => why,
            Err(error) => format!("{why}; {}", failed(error)),
        }
    })
}

pub fn opens_settings(indications: &[u8]) -> bool {
    let supported = indications.get(ATTRIBUTES).copied().unwrap_or(0);
    supported & SETTINGS != 0
}

pub fn firmware_here() -> bool {
    std::fs::read(FIRMWARE).is_ok_and(|bytes| opens_settings(&bytes))
}
