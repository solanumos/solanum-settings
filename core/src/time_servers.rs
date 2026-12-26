use std::io;
use std::path::Path;

use solanum_common::fs;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;

pub const VERB: &str = "time-servers";
pub const NAMES: &str =
    r"(?:[A-Za-z0-9][A-Za-z0-9.:-]{0,252}(?: [A-Za-z0-9][A-Za-z0-9.:-]{0,252}){0,7})?";
const OURS: &str = "/etc/systemd/timesyncd.conf.d/50-solanum.conf";
const SHIPPED: &str = "/etc/systemd/timesyncd.conf";
const UNIT: &str = "systemd-timesyncd.service";
const MOST: u64 = 64 * 1024;
const LONGEST: usize = 253;
const MANY: usize = 8;
const PATIENCE: u64 = 30;

fn listed(path: &str) -> Option<String> {
    let text = fs::read_text(Path::new(path), MOST).ok()?;
    let lines = text.lines().map(str::trim);
    let found = lines.filter_map(|line| line.strip_prefix("NTP")?.trim_start().strip_prefix('='));
    let last = found.last()?;
    Some(last.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub fn servers() -> Result<String, String> {
    Ok(listed(OURS).or_else(|| listed(SHIPPED)).unwrap_or_default())
}

fn server_ok(name: &str) -> bool {
    let first = name.starts_with(|letter: char| letter.is_ascii_alphanumeric());
    let rest = name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b".:-".contains(&byte));
    first && rest && name.len() <= LONGEST
}

pub fn servers_ok(words: &str) -> Result<(), String> {
    let names: Vec<&str> = words.split(' ').filter(|name| !name.is_empty()).collect();
    if names.len() > MANY {
        return Err(t("No more than %d servers fit", &[&MANY]));
    }
    let words = "%s isn't a server's name or address, such as time.cloudflare.com";
    match names.iter().find(|name| !server_ok(name)) {
        Some(odd) => Err(t(words, &[odd])),
        None => Ok(()),
    }
}

fn systemctl(args: &[&str]) -> Result<bool, String> {
    let output = Limit::secs(PATIENCE)
        .capture("systemctl", args)
        .map_err(|error| t("%s didn't run: %s", &[&"systemctl", &error]))?;
    match output.ok() {
        true => Ok(true),
        false if args[0] == "is-active" => Ok(false),
        false => Err(outside::why("systemctl", &output)),
    }
}

pub fn write(words: &str) -> Result<(), String> {
    servers_ok(words)?;
    let failed = |error: io::Error| t("%s couldn't be changed: %s", &[&OURS, &error]);
    if words.is_empty() {
        match std::fs::remove_file(OURS) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(failed(error)),
            _ => {}
        }
    } else {
        let text = format!("[Time]\nNTP={words}\n");
        let folder = Path::new(OURS)
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all);
        folder
            .and_then(|()| fs::install(Path::new(OURS), text.as_bytes(), 0o644))
            .map_err(failed)?;
    }
    if systemctl(&["is-active", "--quiet", UNIT])? {
        systemctl(&["restart", UNIT])?;
    }
    Ok(())
}
