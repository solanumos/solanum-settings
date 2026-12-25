use std::io;
use std::path::Path;

use solanum_common::fs;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;

pub const VERB: &str = "locale";
pub const MAKE: &str = "time-locale";
pub const NAMES: &str = r"[A-Za-z]{1,8}(?:_[A-Z]{2})?(?:\.UTF-8)?(?:@[a-z]{1,16})?";
const SUPPORTED: &str = "/usr/share/i18n/SUPPORTED";
const SOURCES: &str = "/usr/share/i18n/locales";
const GENERATED: &str = "/etc/locale.gen";
const FILE: &str = "/etc/default/locale";
const PROGRAM: &str = "/usr/sbin/locale-gen";
const ARCHIVE: &str = "/usr/lib/locale/locale-archive";
const KEPT: &str = "/usr/lib/locale/.locale-archive.solanum";
const PLAIN: &str = "C.UTF-8";
const UTF8: &str = "UTF-8";
const MOST: u64 = 1 << 20;
const PATIENCE: u64 = 10 * 60;

pub fn here() -> bool {
    Path::new(SUPPORTED).exists() && Path::new(PROGRAM).exists()
}

fn read(path: &str) -> Result<String, String> {
    match fs::read_text(Path::new(path), MOST) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(t("%s couldn't be read: %s", &[&path, &error])),
    }
}

fn supported() -> Vec<String> {
    let text = read(SUPPORTED).unwrap_or_default();
    let named = |line: &str| match line.split_whitespace().collect::<Vec<_>>()[..] {
        [name, UTF8] if !name.starts_with('#') => Some(name.to_string()),
        _ => None,
    };
    text.lines().filter_map(named).collect()
}

pub fn current() -> Result<String, String> {
    let text = read(FILE)?;
    let found = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("LANG="))
        .last();
    let found = found.map(|value| value.trim_matches(['"', '\'']).to_string());
    Ok(found
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| PLAIN.to_string()))
}

pub fn named(file: &str) -> Option<(String, String)> {
    let text = read(&format!("{SOURCES}/{file}")).unwrap_or_default();
    let field = |key: &str| {
        text.lines().map(str::trim).find_map(|line| {
            let rest = line.strip_prefix(key)?;
            let value = rest.trim();
            let quoted = rest.starts_with([' ', '\t']) && value.len() > 2 && value.starts_with('"');
            quoted.then(|| value.trim_matches('"').to_string())
        })
    };
    Some((field("language")?, field("territory")?))
}

pub fn spoken(short: &str) -> Option<String> {
    let start = format!("{short}_");
    let names = supported().into_iter();
    let mut names = names.filter(|name| name.starts_with(&start));
    let file = names.find_map(|name| named(name.split(['.', '@']).next()?));
    file.map(|(language, _)| language)
}

pub fn label(name: &str) -> String {
    let (before, modifier) = name.split_once('@').unwrap_or((name, ""));
    let base = before.split('.').next().unwrap_or(before);
    let file = match modifier {
        "" => base.to_string(),
        modifier => format!("{base}@{modifier}"),
    };
    match named(&file) {
        Some((language, place)) => format!("{language} ({place}), {name}"),
        None => name.to_string(),
    }
}

pub fn choices() -> Vec<(String, String)> {
    let named = |name: String| {
        let label = label(&name);
        (name, label)
    };
    supported().into_iter().map(named).collect()
}

fn write(text: &str) -> Result<(), String> {
    fs::write(Path::new(GENERATED), text.as_bytes())
        .map_err(|error| t("%s couldn't be changed: %s", &[&GENERATED, &error]))
}

fn enable(name: &str) -> Result<String, String> {
    let wanted = format!("{name} {UTF8}");
    let text = read(GENERATED)?;
    let bare = |line: &str| line.trim().trim_start_matches('#').trim() == wanted;
    let mut lines: Vec<&str> = text.lines().filter(|line| !bare(line)).collect();
    lines.push(&wanted);
    write(&format!("{}\n", lines.join("\n")))?;
    Ok(text)
}

fn run(name: &str) -> Result<(), String> {
    let output = Limit::secs(PATIENCE)
        .capture::<&str>(PROGRAM, &[])
        .map_err(|error| t("%s didn't run: %s", &[&"locale-gen", &error]))?;
    if !output.ok() {
        return Err(outside::why("locale-gen", &output));
    }
    if !ready(name) {
        let words = "%s couldn't be made, so nothing changed. The disk may be full: free some space, then try again";
        return Err(t(words, &[&label(name)]));
    }
    Ok(())
}

fn put_back() {
    if std::fs::rename(KEPT, ARCHIVE).is_ok() {
        let _ = std::fs::remove_file(KEPT);
    }
}

fn generate(name: &str) -> Result<(), String> {
    put_back();
    match std::fs::hard_link(ARCHIVE, KEPT) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(t("%s can't be kept: %s", &[&ARCHIVE, &error]));
        }
        _ => {}
    }
    let made = run(name);
    match made {
        Ok(()) => {
            let _ = std::fs::remove_file(KEPT);
        }
        Err(_) => put_back(),
    }
    made
}

fn add(name: &str) -> Result<(), String> {
    let before = enable(name)?;
    let made = generate(name);
    if made.is_err() {
        write(&before)?;
    }
    made
}

fn keep(name: &str) -> Result<(), String> {
    let text = read(FILE)?;
    let ours = |line: &&str| {
        let line = line.trim();
        line.starts_with("LANG=") || line.starts_with("LANGUAGE=")
    };
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| !ours(line))
        .map(str::to_string)
        .collect();
    lines.push(format!("LANG={name}"));
    let text = format!("{}\n", lines.join("\n"));
    fs::write(Path::new(FILE), text.as_bytes())
        .map_err(|error| t("%s couldn't be changed: %s", &[&FILE, &error]))
}

pub fn allows(name: &str) -> Result<(), String> {
    match supported().iter().any(|known| known == name) {
        true => Ok(()),
        false => Err(t("%s isn't a language this computer has", &[&name])),
    }
}

pub fn plain(name: &str) -> bool {
    let letter = |byte: u8| byte.is_ascii_alphanumeric() || b"_.@-".contains(&byte);
    name.starts_with(|first: char| first.is_ascii_alphabetic()) && name.bytes().all(letter)
}

fn listed(name: &str) -> String {
    let (base, modifier) = name.split_once('@').unwrap_or((name, ""));
    let base = base.replace(UTF8, "utf8");
    match modifier {
        "" => base,
        modifier => format!("{base}@{modifier}"),
    }
}

pub fn among(made: &str, name: &str) -> bool {
    let wanted = listed(name);
    made.lines().any(|line| {
        let line = line.trim();
        line == name || line.eq_ignore_ascii_case(&wanted)
    })
}

pub fn ready(name: &str) -> bool {
    let made = outside::run("locale", &["-a"]);
    made.is_ok_and(|made| among(&made.text(), name))
}

pub fn make(name: &str) -> Result<(), String> {
    allows(name)?;
    if name == PLAIN || ready(name) {
        return Ok(());
    }
    add(name)
}

pub fn choose(name: &str) -> Result<(), String> {
    allows(name)?;
    if name != PLAIN {
        add(name)?;
    }
    keep(name)
}
