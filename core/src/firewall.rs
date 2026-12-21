use std::io;
use std::path::Path;

use solanum_common::fs;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;
use crate::values::{NO, YES};

pub const VERB: &str = "firewall";
pub const ON: &str = "yes|no";
pub const OPEN: &str = "firewall-open";
pub const PORTS: &str = r"(?:[1-9][0-9]{0,4}(?::[1-9][0-9]{0,4})?/(?:tcp|udp)(?: [1-9][0-9]{0,4}(?::[1-9][0-9]{0,4})?/(?:tcp|udp)){0,31})?";
const PROGRAM: &str = "/usr/sbin/ufw";
const CONF: &str = "/etc/ufw/ufw.conf";
const TRUSTED: &str = "/etc/solanum/trusted.d";
const OPENED: &str = "open";
const GUARDED: [&str; 2] = ["folders", "media"];
const REFRESH: &str = "/usr/lib/solanum/trust-refresh";
const MOST: u64 = 64 * 1024;
const PATIENCE: u64 = 60;

pub fn here() -> bool {
    Path::new(PROGRAM).exists()
}

fn read(path: &str) -> Result<String, String> {
    match fs::read_text(Path::new(path), MOST) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(t("%s couldn't be read: %s", &[&path, &error])),
    }
}

pub fn on() -> Result<String, String> {
    let text = read(CONF)?;
    let lines = text.lines().map(str::trim);
    let enabled = lines
        .filter_map(|line| line.strip_prefix("ENABLED="))
        .last();
    let yes = enabled.is_some_and(|word| word.trim_matches('"').eq_ignore_ascii_case(YES));
    Ok(if yes { YES } else { NO }.to_string())
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let output = Limit::secs(PATIENCE)
        .capture(program, args)
        .map_err(|error| t("%s didn't run: %s", &[&program, &error]))?;
    if output.ok() {
        Ok(())
    } else {
        Err(outside::why(program, &output))
    }
}

pub fn turn(on: &str) -> Result<(), String> {
    match on {
        YES => run(PROGRAM, &["--force", "enable"]),
        _ if GUARDED.iter().any(|name| trusts(name)) => {
            let words = "Stop sharing folders, music and videos first: without the firewall, every network would reach them";
            Err(t(words, &[]))
        }
        _ => run(PROGRAM, &["disable"]),
    }
}

pub fn reload() -> Result<(), String> {
    run(PROGRAM, &["reload"])
}

pub fn ports() -> Result<String, String> {
    let text = read(&format!("{TRUSTED}/{OPENED}"))?;
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn port_ok(word: &str) -> Result<(), String> {
    let refused = || t("%s isn't a port such as 445/tcp or 5000:5010/udp", &[&word]);
    let (range, kind) = word.split_once('/').ok_or_else(refused)?;
    let (low, high) = range.split_once(':').unwrap_or((range, range));
    let number = |text: &str| {
        let digits = text.bytes().all(|b| b.is_ascii_digit());
        let plain = !text.is_empty() && text.len() <= 5 && digits && !text.starts_with('0');
        text.parse::<u16>().ok().filter(|port| plain && *port > 0)
    };
    let whole = !range.contains(':');
    match (number(low), number(high), kind) {
        (Some(low), Some(high), "tcp" | "udp") if whole || low < high => Ok(()),
        _ => Err(refused()),
    }
}

pub fn ports_ok(words: &str) -> Result<(), String> {
    words
        .split(' ')
        .filter(|word| !word.is_empty())
        .try_for_each(port_ok)
}

fn refresh() -> Result<(), String> {
    match Path::new(REFRESH).exists() {
        true => run(REFRESH, &[]),
        false => Ok(()),
    }
}

pub fn refreshes() -> bool {
    Path::new(REFRESH).exists()
}

pub fn trusts(name: &str) -> bool {
    Path::new(TRUSTED).join(name).exists()
}

pub fn forget(name: &str) -> Result<(), String> {
    let path = Path::new(TRUSTED).join(name);
    match std::fs::remove_file(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(t("%s couldn't be changed: %s", &[&path.display(), &error]))
        }
        _ => Ok(()),
    }
}

pub fn trust(name: &str, words: &str) -> Result<(), String> {
    if words.is_empty() {
        forget(name)?;
        return refresh();
    }
    if !Path::new(REFRESH).exists() {
        let words = "Nothing opens the ports: the network's own package isn't installed";
        return Err(t(words, &[]));
    }
    let path = Path::new(TRUSTED).join(name);
    let text = format!("{words}\n");
    std::fs::create_dir_all(TRUSTED)
        .and_then(|()| fs::install(&path, text.as_bytes(), 0o644))
        .map_err(|error| t("%s couldn't be changed: %s", &[&path.display(), &error]))?;
    run(REFRESH, &[])
}

pub fn open(words: &str) -> Result<(), String> {
    ports_ok(words)?;
    let words: Vec<&str> = words.split_whitespace().collect();
    trust(OPENED, &words.join(" "))
}
