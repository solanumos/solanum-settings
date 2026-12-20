use std::io;
use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::words::t;

pub const VERB: &str = "auto-login";
pub const NAMES: &str = "[a-z_][a-z0-9_-]{0,31}";
pub const NOBODY: &str = "nobody";
const PROGRAM: &str = "/usr/bin/sddm";
const SESSIONS: &str = "/usr/share/wayland-sessions";
const SESSION: &str = "solanum.desktop";
const SHIPPED: &str = "/usr/lib/sddm/sddm.conf.d";
const OURS: &str = "/etc/sddm.conf.d/20-solanum-autologin.conf";
const LAST: &str = "/etc/sddm.conf";
const PEOPLE: &str = "/etc/passwd";
const FIRST: u32 = 1000;
const ENDS: u32 = 60_000;
const SHUT: [&str; 2] = ["nologin", "false"];
const MOST: u64 = 1 << 20;

pub fn here() -> bool {
    Path::new(PROGRAM).exists() && Path::new(SESSIONS).join(SESSION).exists()
}

pub fn people() -> Vec<(String, String)> {
    let text = fs::read_text(Path::new(PEOPLE), MOST).unwrap_or_default();
    let person = |line: &str| {
        let fields: Vec<&str> = line.split(':').collect();
        let [name, _, id, _, words, _, shell] = fields[..] else {
            return None;
        };
        let id: u32 = id.parse().ok()?;
        let shut = shell
            .rsplit('/')
            .next()
            .is_some_and(|shell| SHUT.contains(&shell));
        let full = words.split(',').next().unwrap_or_default().trim();
        let label = if full.is_empty() { name } else { full };
        ((FIRST..ENDS).contains(&id) && !shut).then(|| (name.to_string(), label.to_string()))
    };
    text.lines().filter_map(person).collect()
}

fn files() -> Vec<PathBuf> {
    let folder = |path: &Path| {
        let entries = std::fs::read_dir(path).into_iter().flatten().flatten();
        let mut files: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
        files.retain(|file| file.extension().is_some_and(|end| end == "conf"));
        files.sort();
        files
    };
    let own = Path::new(OURS).parent().map(folder);
    let mut files = folder(Path::new(SHIPPED));
    files.extend(own.into_iter().flatten());
    files.push(PathBuf::from(LAST));
    files
}

fn named(file: &Path) -> Option<String> {
    let text = fs::read_text(file, MOST).ok()?;
    let mut ours = false;
    let mut found = None;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            ours = line == "[Autologin]";
        }
        let user = line
            .strip_prefix("User")
            .and_then(|rest| rest.trim_start().strip_prefix('='));
        if let Some(user) = user.filter(|_| ours) {
            found = Some(user.trim().to_string());
        }
    }
    found
}

fn now() -> Option<(PathBuf, String)> {
    let mut files = files().into_iter().rev();
    files.find_map(|file| named(&file).map(|name| (file, name)))
}

pub fn who() -> String {
    let name = now().map(|(_, name)| name).filter(|name| !name.is_empty());
    name.unwrap_or_else(|| NOBODY.to_string())
}

fn failed(error: &io::Error) -> String {
    t("%s couldn't be changed: %s", &[&OURS, error])
}

fn forget() -> Result<(), String> {
    match std::fs::remove_file(OURS) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failed(&error)),
        _ => Ok(()),
    }
}

pub fn write(name: &str) -> Result<(), String> {
    if name == NOBODY {
        forget()?;
    } else {
        if !people().iter().any(|(each, _)| each == name) {
            return Err(t("%s has no account to log in to here", &[&name]));
        }
        if !here() {
            return Err(t(
                "The login screen isn't Solanum's, so nobody logs in by itself",
                &[],
            ));
        }
        let text = format!("[Autologin]\nUser={name}\nSession={SESSION}\nRelogin=false\n");
        let folder = Path::new(OURS)
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all);
        let done = folder.and_then(|()| fs::install(Path::new(OURS), text.as_bytes(), 0o644));
        done.map_err(|error| failed(&error))?;
    }
    match now() {
        Some((file, other)) if file != Path::new(OURS) && !other.is_empty() && other != name => {
            Err(t(
                "%s says who logs in, so change it there",
                &[&file.display()],
            ))
        }
        _ => Ok(()),
    }
}
