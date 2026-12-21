use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use solanum_common::fs;

use super::rules::value;
use crate::people::Person;

const KINDS: [&str; 7] = [
    "ssh-ed25519",
    "ssh-rsa",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "sk-ssh-ed25519@openssh.com",
    "sk-ecdsa-sha2-nistp256@openssh.com",
];
const AUTHORITY: &str = "cert-authority";
const NONE: &str = "none";
const YES: &str = "yes";
const OTHERS_WRITE: u32 = 0o022;
const MOST: u64 = 1 << 20;

fn decoded(text: &str) -> Option<Vec<u8>> {
    let digit = |byte: u8| match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let (mut bytes, mut held, mut bits) = (Vec::new(), 0u32, 0);
    for byte in text.trim_end_matches('=').bytes() {
        held = ((held << 6) | u32::from(digit(byte)?)) & 0xff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
        }
    }
    Some(bytes)
}

fn whole(blob: &str, kind: &str) -> bool {
    let Some(bytes) = decoded(blob) else {
        return false;
    };
    let (mut rest, mut parts) = (bytes.as_slice(), Vec::new());
    while let Some((size, after)) = rest.split_at_checked(4) {
        let size = size
            .iter()
            .fold(0, |size, byte| (size << 8) | usize::from(*byte));
        let Some((part, after)) = after.split_at_checked(size) else {
            return false;
        };
        parts.push(part);
        rest = after;
    }
    let full = parts.iter().all(|part| !part.is_empty());
    rest.is_empty() && full && parts.len() > 1 && parts[0] == kind.as_bytes()
}

fn past_options(line: &str) -> Option<&str> {
    let (mut quoted, mut before) = (false, ' ');
    let end = line.find(|letter: char| {
        quoted ^= letter == '"' && before != '\\';
        before = letter;
        letter.is_whitespace() && !quoted
    })?;
    let (options, rest) = line.split_at(end);
    (!options.contains(AUTHORITY)).then_some(rest)
}

fn key(line: &str) -> bool {
    let mut words = line.split_whitespace();
    let kind = words.next().unwrap_or_default();
    KINDS.contains(&kind) && words.next().is_some_and(|blob| whole(blob, kind))
}

pub fn usable(line: &str) -> bool {
    let line = line.trim();
    !line.starts_with('#') && (key(line) || past_options(line).is_some_and(key))
}

fn files(root: &Path, person: &Person, said: &str) -> Vec<PathBuf> {
    let home = person.home.display().to_string();
    let named = |word: &str| {
        let parts = word.split("%%").map(|part| {
            let part = part.replace("%h", &home).replace("%u", &person.login);
            part.replace("%U", &person.id.to_string())
        });
        let path = person.home.join(parts.collect::<Vec<_>>().join("%"));
        root.join(path.strip_prefix("/").unwrap_or(&path))
    };
    let words = value(said, "authorizedkeysfile").split_whitespace();
    words.filter(|word| *word != NONE).map(named).collect()
}

fn theirs_alone(root: &Path, person: &Person, file: &Path) -> bool {
    let home = root.join(person.home.strip_prefix("/").unwrap_or(&person.home));
    let ends = [&home, root].map(|end| end.canonicalize().unwrap_or_default());
    let Ok(file) = file.canonicalize() else {
        return false;
    };
    let safe = |path: &Path| {
        let info = path.metadata();
        info.is_ok_and(|info| {
            [0, person.id].contains(&info.uid()) && info.mode() & OTHERS_WRITE == 0
        })
    };
    for path in file.ancestors() {
        if !safe(path) {
            return false;
        }
        if ends.iter().any(|end| end == path) {
            break;
        }
    }
    file.is_file()
}

pub fn has(root: &Path, person: &Person, said: &str) -> bool {
    if value(said, "pubkeyauthentication") != YES {
        return false;
    }
    let looked_up = ["authorizedkeyscommand", "trustedusercakeys"];
    if looked_up
        .iter()
        .any(|key| ![NONE, ""].contains(&value(said, key)))
    {
        return true;
    }
    let strict = value(said, "strictmodes") != "no";
    files(root, person, said).iter().any(|file| {
        let text = fs::read_text(file, MOST).unwrap_or_default();
        text.lines().any(usable) && (!strict || theirs_alone(root, person, file))
    })
}
