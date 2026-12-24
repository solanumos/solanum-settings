use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use solanum_common::run::Limit;
use solanum_common::words::t;
use solanum_common::{fs, paths};

pub const MAKER: &str = "ssh-keygen";
pub const ADDER: &str = "ssh-add";
const PUBLIC: &str = ".pub";
const MAIN: &str = "id_ed25519";
const KINDS: [&str; 3] = ["ssh-", "ecdsa-", "sk-"];
const PRIVATE: &str = "PRIVATE KEY";
const SOCKET: &str = "SSH_AUTH_SOCK";
const LONGEST: usize = 32;
const MOST: u64 = 16 * 1024;
const PATIENCE: u64 = 10;
const NO_KEYS: i32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Key {
    pub file: String,
    pub kind: String,
    pub print: String,
    pub comment: String,
    pub whole: bool,
    pub held: bool,
}

pub fn folder() -> PathBuf {
    paths::home().join(".ssh")
}

pub fn public(folder: &Path, file: &str) -> Result<String, String> {
    let refused = || t("%s isn't the public half of a key", &[&file]);
    let plain = !file.starts_with('.') && !file.contains(['/', '\0']);
    if !plain || !file.ends_with(PUBLIC) {
        return Err(refused());
    }
    let path = folder.join(file);
    let text = fs::read_text(&path, MOST)
        .map_err(|error| t("%s can't be read: %s", &[&path.display(), &error]))?;
    let line = text.trim();
    let known = KINDS.iter().any(|kind| line.starts_with(kind));
    if !known || line.lines().count() != 1 || line.contains(PRIVATE) {
        return Err(refused());
    }
    Ok(line.to_string())
}

pub fn place(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let letter = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    let plain = name.bytes().next().is_none_or(letter)
        && name.len() <= LONGEST
        && name
            .bytes()
            .all(|byte| letter(byte) || b"_-".contains(&byte));
    if !plain {
        let words = "A key's name takes small letters, digits, - and _, 32 at most, such as github";
        return Err(t(words, &[]));
    }
    let file = match name {
        "" => MAIN.to_string(),
        name => format!("{MAIN}_{name}"),
    };
    let path = folder.join(&file);
    let public = folder.join(format!("{file}{PUBLIC}"));
    let taken = [&path, &public]
        .iter()
        .any(|path| path.symlink_metadata().is_ok());
    if taken {
        let words = "You have a key called %s already: give the new one another name";
        return Err(t(words, &[&file]));
    }
    Ok(path)
}

pub fn ready(folder: &Path) -> Result<(), String> {
    match DirBuilder::new().mode(0o700).create(folder) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
            Err(t("%s can't be made: %s", &[&folder.display(), &error]))
        }
        _ => Ok(()),
    }
}

pub fn told(line: &str) -> Option<(String, String, String)> {
    let mut words = line.split_whitespace();
    let print = words.nth(1)?.to_string();
    let mut rest: Vec<&str> = words.collect();
    let kind = rest.pop()?.trim_matches(['(', ')']).to_string();
    Some((kind, print, rest.join(" ")))
}

pub fn agent() -> Option<Vec<String>> {
    let socket = std::env::var_os(SOCKET).filter(|socket| Path::new(socket).exists())?;
    let output = Limit::secs(PATIENCE)
        .env(SOCKET, socket)
        .capture(ADDER, &["-L"])
        .ok()?;
    let text = output.text();
    match output.code {
        Some(0) => Some(text.lines().map(str::to_string).collect()),
        Some(NO_KEYS) => Some(Vec::new()),
        _ => None,
    }
}

fn blob(line: &str) -> Option<&str> {
    line.split_whitespace().nth(1)
}

fn key(folder: &Path, file: &str, held: &[String]) -> Option<Key> {
    let line = public(folder, file).ok()?;
    let path = folder.join(file).display().to_string();
    let output = Limit::secs(PATIENCE).capture(MAKER, &["-l", "-f", &path]);
    let said = output.ok().filter(|output| output.ok());
    let said = said.and_then(|output| told(output.text().trim()));
    let (kind, print, comment) = said.unwrap_or_default();
    Some(Key {
        whole: folder.join(file.strip_suffix(PUBLIC)?).exists(),
        held: held.iter().any(|other| blob(other) == blob(&line)),
        file: file.to_string(),
        kind,
        print,
        comment,
    })
}

pub fn keys(held: &[String]) -> Vec<Key> {
    let folder = folder();
    let entries = std::fs::read_dir(&folder).into_iter().flatten().flatten();
    let names = entries.filter_map(|entry| entry.file_name().into_string().ok());
    let mut names: Vec<String> = names.filter(|name| name.ends_with(PUBLIC)).collect();
    names.sort();
    let key = |name: &String| key(&folder, name, held);
    names.iter().filter_map(key).collect()
}

pub fn private(folder: &Path, file: &str) -> Result<PathBuf, String> {
    public(folder, file)?;
    let path = folder.join(file.strip_suffix(PUBLIC).unwrap_or(file));
    match path.is_file() {
        true => Ok(path),
        false => Err(t("The private half of %s isn't here", &[&file])),
    }
}
