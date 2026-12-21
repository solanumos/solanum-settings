use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, Metadata};
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

use solanum_common::{fs, log};

const RESET: &str = "/usr/share/solanum/reset.d";
const OWN: &str = ".config/solanum/";
const SHIPPED: &str = "/usr/share/solanum";
const STAYS: [&str; 2] = ["backup/password", "backup/keys"];
const NAMES: [&str; 12] = [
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
const WORDS: [&str; 13] = [
    "password",
    "passwd",
    "passphrase",
    "secret",
    "token",
    "psk",
    "api_key",
    "api-key",
    "apikey",
    "access_key",
    "access-key",
    "private_key",
    "private-key",
];
const PRIVATE: &str = "PRIVATE KEY-----";
const TEMPORARY: &str = ".solanum-";
const DEEPEST: usize = 16;
const LOOKED: u64 = 1 << 20;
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

fn given(line: &str) -> bool {
    WORDS.iter().any(|word| {
        line.match_indices(word).any(|(at, _)| {
            let rest = &line[at + word.len()..];
            let rest = rest.trim_start_matches(|letter: char| {
                letter.is_ascii_alphanumeric() || "_-".contains(letter)
            });
            let rest = rest.trim_start_matches(['"', '\'', ' ', '\t', ')']);
            let value = rest.strip_prefix(['=', ':']);
            value.is_some_and(|value| {
                !value
                    .trim_matches(['"', '\'', ' ', '\t', ',', ';'])
                    .is_empty()
            })
        })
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

pub fn secret_text(data: &[u8]) -> bool {
    let text = String::from_utf8_lossy(data);
    if text.contains(PRIVATE) {
        return true;
    }
    if data.contains(&0) {
        return false;
    }
    let mut lines = text.lines().map(str::to_ascii_lowercase);
    lines.any(|line| given(&line) || signed_in(&line))
}

pub fn shipped(target: &Path) -> bool {
    let plain = |part: Component| matches!(part, Component::RootDir | Component::Normal(_));
    target.starts_with(SHIPPED) && target.components().all(plain)
}

fn start(path: &Path) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    let file = File::open(path).ok()?;
    file.take(LOOKED).read_to_end(&mut data).ok()?;
    Some(data)
}

struct Look<'a> {
    root: &'a Path,
    stays: &'a [String],
    found: Found,
}

impl Look<'_> {
    fn file(&self, rel: &str, info: &Metadata) -> Option<Kept> {
        let open = info.is_file() && !secret_name(rel);
        let data = open.then(|| start(&self.root.join(rel))).flatten()?;
        let mode = info.permissions().mode() & MODE;
        (!secret_text(&data)).then_some(Kept::File(mode))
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
        let kept = match target.filter(|target| shipped(target)) {
            Some(target) => Some(Kept::Link(target)),
            None => path.metadata().ok().and_then(|info| self.file(&rel, &info)),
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
    let mut look = Look {
        root,
        stays,
        found: Found::default(),
    };
    look.folder("", 0);
    look.found
}
