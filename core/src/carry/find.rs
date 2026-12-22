use std::collections::{BTreeMap, BTreeSet};
use std::fs::Metadata;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

use solanum_common::{fs, log};

const RESET: &str = "/usr/share/solanum/reset.d";
const OWN: &str = ".config/solanum/";
const SHIPPED: &str = "/usr/share/solanum";
const STAYS: [&str; 2] = ["backup/password", "backup/keys"];
const NAMES: [&str; 13] = [
    "cookies",
    "credentials",
    "netrc",
    "passphrase",
    "passwd",
    "password",
    "passwords",
    "secret",
    "secrets",
    "token",
    "tokens",
    "id_rsa",
    "id_ed25519",
];
const ENDS: [&str; 8] = ["age", "gpg", "jks", "kdbx", "key", "p12", "pem", "pfx"];
const WORDS: [&str; 16] = [
    "password",
    "passwd",
    "passphrase",
    "secret",
    "token",
    "psk",
    "apikey",
    "accesskey",
    "authkey",
    "privatekey",
    "presharedkey",
    "wepkey",
    "cookie",
    "bearer",
    "authorization",
    "credential",
];
const MARKS: [&str; 3] = ["PRIVATE KEY", "AGE-SECRET-KEY-", "Private-Lines:"];
const BEARER: &str = "bearer";
const TOKEN: usize = 8;
const TEMPORARY: &str = ".solanum-";
const DEEPEST: usize = 16;
const ABOVE: usize = 2;
const LONGEST: u64 = 8 << 20;
const MOST: u64 = 64 * 1024;
const MODE: u32 = 0o755;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    File(u32),
    Link(PathBuf),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub kept: BTreeMap<String, Kept>,
    pub left: BTreeSet<String>,
    pub odd: BTreeSet<String>,
}

pub fn within(path: &str, folder: &str) -> bool {
    let rest = path.strip_prefix(folder);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

pub fn stays_in(text: &str) -> Vec<String> {
    let lines = text.lines().map(str::trim);
    let lines = lines.filter_map(|line| line.strip_prefix('!')?.strip_prefix(OWN));
    lines
        .map(|line| line.trim_matches('/').to_string())
        .collect()
}

pub fn stays() -> Vec<String> {
    let mut stays: Vec<String> = STAYS.map(str::to_string).to_vec();
    let entries = std::fs::read_dir(RESET).into_iter().flatten().flatten();
    for entry in entries {
        match fs::read_text(&entry.path(), MOST) {
            Ok(text) => stays.extend(stays_in(&text)),
            Err(error) => log::warn(format_args!(
                "{} can't be read: {error}",
                entry.path().display()
            )),
        }
    }
    stays
}

pub fn secret_name(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let name = name.trim_start_matches('.');
    let (stem, end) = name.split_once('.').unwrap_or((name, ""));
    let end = end.rsplit('.').next().unwrap_or(end);
    NAMES.contains(&stem) || ENDS.contains(&end)
}

fn squeezed(text: &str) -> String {
    let letters = text.chars().filter(|letter| !"_-".contains(*letter));
    letters.flat_map(char::to_lowercase).collect()
}

fn full(value: &str) -> bool {
    let value = value.trim_matches([' ', '\t', ',', ';', '}', ']']);
    !matches!(value, "" | "\"\"" | "''")
}

fn given(line: &str) -> bool {
    WORDS.iter().any(|word| {
        line.match_indices(word).any(|(at, _)| {
            let rest = &line[at + word.len()..];
            let rest = rest.trim_start_matches(|letter: char| letter.is_ascii_alphanumeric());
            let rest = rest.trim_start_matches(['"', '\'', ' ', '\t', ')']);
            rest.strip_prefix(['=', ':']).is_some_and(full)
        })
    })
}

fn handed(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    words.windows(2).any(|pair| {
        let name = squeezed(pair[0].trim_start_matches(['"', '\'']));
        let flag = pair[0].starts_with('-') && WORDS.iter().any(|word| name.ends_with(word));
        let bearer = name == BEARER && pair[1].len() >= TOKEN;
        bearer || (flag && !pair[1].starts_with('-') && full(pair[1]))
    })
}

fn signed_in(line: &str) -> bool {
    line.match_indices("://").any(|(at, _)| {
        let rest = &line[at + 3..];
        let end = rest.find(['/', ' ', '\t', '"', '\'']).unwrap_or(rest.len());
        let who = rest[..end].rsplit_once('@').map(|(who, _)| who);
        let password = who.and_then(|who| who.split_once(':'));
        password.is_some_and(|(_, password)| !password.is_empty())
    })
}

fn joined(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim) {
        match lines.last_mut().filter(|last| last.ends_with(':')) {
            Some(last) => {
                last.push(' ');
                last.push_str(line);
            }
            None => lines.push(line.to_string()),
        }
    }
    lines
}

pub fn secret_text(text: &str) -> bool {
    let secret = |line: &String| given(&squeezed(line)) || handed(line) || signed_in(line);
    MARKS.iter().any(|mark| text.contains(mark)) || joined(text).iter().any(secret)
}

pub fn text(path: &Path) -> Option<String> {
    let text = String::from_utf8(fs::read(path, LONGEST).ok()?).ok()?;
    (!text.contains('\0')).then_some(text)
}

pub fn shipped(target: &Path) -> bool {
    let plain = |part: Component| matches!(part, Component::RootDir | Component::Normal(_));
    target.starts_with(SHIPPED) && target.components().all(plain)
}

struct Look<'a> {
    root: &'a Path,
    home: Option<PathBuf>,
    stays: &'a [String],
    found: Found,
}

impl Look<'_> {
    fn yours(&self, path: &Path) -> bool {
        let target = path.canonicalize().ok();
        let home = self.home.as_ref();
        target
            .zip(home)
            .is_some_and(|(target, home)| target.starts_with(home))
    }

    fn file(&mut self, rel: &str, info: &Metadata) -> Option<Kept> {
        if !info.is_file() || secret_name(rel) {
            return None;
        }
        let Some(text) = text(&self.root.join(rel)) else {
            self.found.odd.insert(rel.to_string());
            return None;
        };
        let mode = info.permissions().mode() & MODE;
        (!secret_text(&text)).then_some(Kept::File(mode))
    }

    fn one(&mut self, rel: String, depth: usize) {
        let path = self.root.join(&rel);
        let Ok(info) = path.symlink_metadata() else {
            return;
        };
        if self.stays.iter().any(|stay| within(&rel, stay)) {
            self.found.left.insert(rel);
            return;
        }
        if info.is_dir() {
            return match depth {
                DEEPEST => drop(self.found.left.insert(rel)),
                _ => self.folder(&rel, depth + 1),
            };
        }
        let target = std::fs::read_link(&path).ok();
        let kept = match target {
            Some(target) if shipped(&target) => Some(Kept::Link(target)),
            Some(_) if !self.yours(&path) => None,
            _ => path.metadata().ok().and_then(|info| self.file(&rel, &info)),
        };
        match kept {
            Some(kept) => drop(self.found.kept.insert(rel, kept)),
            None => drop(self.found.left.insert(rel)),
        }
    }

    fn folder(&mut self, rel: &str, depth: usize) {
        let entries = std::fs::read_dir(self.root.join(rel));
        for entry in entries.into_iter().flatten().flatten() {
            let name = entry.file_name();
            let shown = name.to_string_lossy();
            let inside = match rel {
                "" => shown.to_string(),
                rel => format!("{rel}/{shown}"),
            };
            if shown.starts_with('.') && shown.contains(TEMPORARY) {
                continue;
            }
            if name.to_str().is_none() || shown.contains(char::is_control) {
                self.found.left.insert(inside);
                continue;
            }
            self.one(inside, depth);
        }
    }
}

pub fn found(root: &Path, stays: &[String]) -> Found {
    let home = root.ancestors().nth(ABOVE);
    let mut look = Look {
        root,
        home: home.and_then(|home| home.canonicalize().ok()),
        stays,
        found: Found::default(),
    };
    look.folder("", 0);
    look.found
}
