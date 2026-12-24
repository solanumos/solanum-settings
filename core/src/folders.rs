use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::words::t;

use crate::people::{Person, Run, weakness};

pub const VERB: &str = "folder-sharing";
pub const ACTS: &str = "add|remove|password";
pub const ADD: &str = "add";
pub const REMOVE: &str = "remove";
pub const PASSWORD: &str = "password";
pub const NAMES: &str = r"[\p{L}\p{N}](?:[\p{L}\p{N} _-]{0,38}[\p{L}\p{N}])?";
pub const PATHS: &str = r"/[^\p{Cc}%\\]{1,1000}";
pub const HOWS: &str = "read|write";
pub const WRITE: &str = "write";
pub const CONF: &str = "/etc/samba/solanum.conf";
pub const PROGRAM: &str = "/usr/sbin/smbd";
pub const TRUSTED: &str = "folders";
pub const PORTS: &str = "445/tcp";
const DEBIANS: &str = "/etc/samba/smb.conf";
const OURS: &str = "solanum-folders.service";
const THEIRS: [&str; 2] = ["smbd.service", "nmbd.service"];
const USUAL: [&str; 4] = ["global", "homes", "printers", "print$"];
const TAKEN: [&str; 6] = ["global", "homes", "printers", "print$", "ipc$", "admin$"];
const LONGEST: usize = 40;
const MODE: u32 = 0o644;
const MOST: u64 = 1 << 20;
const START: &str = "[global]
   server role = standalone server
   workgroup = WORKGROUP
   server string = %h
   smb ports = 445
   disable netbios = yes
   server min protocol = SMB3
   map to guest = never
   restrict anonymous = 2
   load printers = no
   printcap name = /dev/null
   disable spoolss = yes
   wide links = no
   allow insecure wide links = no
   usershare max shares = 0
   logging = systemd
";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Share {
    pub name: String,
    pub path: String,
    pub owner: String,
    pub write: bool,
}

fn sections(text: &str) -> Vec<(String, Vec<(&str, &str)>)> {
    let mut found: Vec<(String, Vec<(&str, &str)>)> = Vec::new();
    for line in text.lines().map(str::trim) {
        let name = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'));
        if let Some(name) = name {
            found.push((name.to_string(), Vec::new()));
        } else if let (Some((_, keys)), Some((key, value))) =
            (found.last_mut(), line.split_once('='))
        {
            keys.push((key.trim(), value.trim()));
        }
    }
    found
}

pub fn shares_in(text: &str) -> Vec<Share> {
    let share = |(name, keys): (String, Vec<(&str, &str)>)| {
        let value = |key: &str| {
            let found = keys.iter().find(|(own, _)| *own == key);
            found.map(|(_, value)| value.to_string())
        };
        Some(Share {
            path: value("path")?,
            owner: value("valid users")?,
            write: value("read only")? == "no",
            name,
        })
    };
    sections(text).into_iter().filter_map(share).collect()
}

pub fn text(shares: &[Share]) -> String {
    let section = |share: &Share| {
        let read_only = if share.write { "no" } else { "yes" };
        format!(
            "\n[{}]\n   path = {}\n   valid users = {}\n   read only = {read_only}\n",
            share.name, share.path, share.owner
        )
    };
    let sections: Vec<String> = shares.iter().map(section).collect();
    format!("{START}{}", sections.concat())
}

pub fn by_hand(debians: &str) -> Option<String> {
    let names = sections(debians).into_iter().map(|(name, _)| name);
    let mut own = names.filter(|name| !USUAL.contains(&name.to_lowercase().as_str()));
    own.next()
}

fn plain(letter: char) -> bool {
    letter.is_alphanumeric() || " _-".contains(letter)
}

pub fn suggested(folder: &str) -> String {
    let kept: String = folder.chars().filter(|letter| plain(*letter)).collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(LONGEST).collect();
    let name = name.trim_matches(|letter: char| !letter.is_alphanumeric());
    name_ok(name).map_or(String::new(), |()| name.to_string())
}

pub fn name_ok(name: &str) -> Result<(), String> {
    let ends = [name.chars().next(), name.chars().last()];
    let ends = ends
        .iter()
        .all(|end| end.is_some_and(char::is_alphanumeric));
    let taken = TAKEN.contains(&name.to_lowercase().as_str());
    if ends && !taken && name.chars().count() <= LONGEST && name.chars().all(plain) {
        return Ok(());
    }
    let words = "A shared folder's name takes up to 40 letters, digits, spaces, - and _";
    Err(t(words, &[]))
}

pub struct Folders<'a> {
    pub root: &'a Path,
    pub run: Run<'a>,
    pub trust: &'a dyn Fn(&str) -> Result<(), String>,
    pub guarded: bool,
}

impl Folders<'_> {
    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    fn read(&self, path: &str) -> Result<String, String> {
        match fs::read_text(&self.at(path), MOST) {
            Ok(text) => Ok(text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            Err(error) => Err(t("%s couldn't be read: %s", &[&path, &error])),
        }
    }

    fn folder(&self, person: &Person, path: &str) -> Result<String, String> {
        let failed = |error: io::Error| t("%s can't be shared: %s", &[&path, &error]);
        let real = Path::new(path).canonicalize().map_err(failed)?;
        let info = real.symlink_metadata().map_err(failed)?;
        let home = person.home.canonicalize().map_err(failed)?;
        let inside = real.strip_prefix(&home).ok();
        let hidden = inside.is_some_and(|inside| {
            let mut parts = inside.iter().map(|part| part.to_string_lossy());
            parts.any(|part| part.starts_with('.'))
        });
        let whole = home.starts_with(&real);
        let shown = real.to_str().unwrap_or_default();
        let odd = shown.contains(['%', '\\', '"']) || shown.contains(char::is_control);
        if !info.is_dir() || info.uid() != person.id {
            return Err(t("%s isn't a folder of yours", &[&path]));
        }
        if whole || hidden {
            let words = "%s holds more than you'd share, such as your keys: choose a folder inside your home";
            return Err(t(words, &[&path]));
        }
        if shown.is_empty() || odd || shown.trim() != shown {
            return Err(t(
                "%s has a letter in its name that Samba can't take",
                &[&path],
            ));
        }
        Ok(shown.to_string())
    }

    pub fn password(&self, login: &str, password: &str) -> Result<(), String> {
        if let Some(why) = weakness(password) {
            return Err(why);
        }
        let args = ["-c", CONF, "-s", "-a", login];
        (self.run)(
            "smbpasswd",
            &args,
            Some(&format!("{password}\n{password}\n")),
        )
    }

    pub fn known(&self, login: &str) -> bool {
        (self.run)("pdbedit", &["-L", "-u", login], None).is_ok()
    }

    fn settled(&self, before: &[Share], after: &[Share]) -> Result<(), String> {
        let conf = self.at(CONF);
        let failed = |error: io::Error| t("%s couldn't be changed: %s", &[&CONF, &error]);
        if after.is_empty() {
            let stopped = match before.is_empty() {
                true => Ok(()),
                false => (self.run)("systemctl", &["disable", "--now", OURS], None),
            };
            let shut = (self.trust)("");
            let gone = match std::fs::remove_file(&conf) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failed(error)),
                _ => Ok(()),
            };
            return stopped.and(shut).and(gone);
        }
        conf.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| fs::install(&conf, text(after).as_bytes(), MODE))
            .map_err(failed)?;
        if before.is_empty() {
            let _ = (self.run)(
                "systemctl",
                &["disable", "--now", THEIRS[0], THEIRS[1]],
                None,
            );
        }
        (self.trust)(PORTS)?;
        (self.run)("systemctl", &["enable", OURS], None)?;
        (self.run)("systemctl", &["reload-or-restart", OURS], None)
    }

    fn change(&self, before: &[Share], after: &[Share]) -> Result<(), String> {
        self.settled(before, after).map_err(|why| {
            let back = self.settled(after, before);
            back.err()
                .map_or(why.clone(), |more| format!("{why}; {more}"))
        })
    }

    pub fn fits(&self, person: &Person, share: &Share) -> Result<Share, String> {
        name_ok(&share.name)?;
        let path = self.folder(person, &share.path)?;
        if !self.guarded {
            let words = "Turn the firewall on first: it's what keeps your folders from networks you don't trust";
            return Err(t(words, &[]));
        }
        if let Some(name) = by_hand(&self.read(DEBIANS)?) {
            let words = "Samba shares %s by its own file, %s, so add folders there";
            return Err(t(words, &[&name, &DEBIANS]));
        }
        let same = |other: &Share| other.name.to_lowercase() == share.name.to_lowercase();
        if shares_in(&self.read(CONF)?).iter().any(same) {
            let words = "%s is shared already: choose another name";
            return Err(t(words, &[&share.name]));
        }
        Ok(Share {
            path,
            owner: person.login.clone(),
            ..share.clone()
        })
    }

    pub fn add(
        &self,
        person: &Person,
        share: &Share,
        password: Option<&str>,
    ) -> Result<(), String> {
        let share = self.fits(person, share)?;
        let before = shares_in(&self.read(CONF)?);
        let after = [before.as_slice(), &[share]].concat();
        self.change(&before, &after)?;
        let set = password.map_or(Ok(()), |password| self.password(&person.login, password));
        set.map_err(|why| match self.change(&after, &before) {
            Ok(()) => why,
            Err(more) => format!("{why}; {more}"),
        })
    }

    pub fn remove(&self, login: &str, name: &str) -> Result<(), String> {
        let before = shares_in(&self.read(CONF)?);
        let ours = |share: &Share| share.name == name && share.owner == login;
        if !before.iter().any(ours) {
            return Err(t("You share no folder named %s", &[&name]));
        }
        let after: Vec<Share> = before
            .iter()
            .filter(|share| !ours(share))
            .cloned()
            .collect();
        self.change(&before, &after)
    }

    fn password_gone(&self, login: &str) -> Result<(), String> {
        if !self.at(PROGRAM).exists() {
            return Ok(());
        }
        (self.run)("pdbedit", &["-L"], None)?;
        match self.known(login) {
            true => (self.run)("pdbedit", &["-x", "-u", login], None),
            false => Ok(()),
        }
    }

    pub fn forget(&self, login: &str) -> Result<(), String> {
        let before = shares_in(&self.read(CONF)?);
        let theirs = |share: &&Share| share.owner != login;
        let after: Vec<Share> = before.iter().filter(theirs).cloned().collect();
        let shared = after.len() < before.len();
        if shared {
            self.change(&before, &after)?;
        }
        self.password_gone(login).map_err(|why| {
            let back = if shared {
                self.change(&after, &before)
            } else {
                Ok(())
            };
            back.err()
                .map_or(why.clone(), |more| format!("{why}; {more}"))
        })
    }
}
