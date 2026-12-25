use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::words::t;

use crate::disks::Mount;
use crate::values::{NO, YES};
use crate::{account, login, picture, u2f};

pub const ADD: &str = "add";
pub const REMOVE: &str = "remove";
pub const ADMIN: &str = "admin";
pub const PASSWORD: &str = "password";
pub const NEW: &str = "[a-z][a-z0-9_-]{0,31}";
pub const KINDS: &str = "admin|standard";
pub const STANDARD: &str = "standard";
pub const FILES: &str = "keep|delete";
pub const KEEP: &str = "keep";
pub const DELETE: &str = "delete";
pub const ON: &str = "yes|no";
pub const PASSWD: &str = "/etc/passwd";
const GROUP: &str = "/etc/group";
pub const SHADOW: &str = "/etc/shadow";
const HOMES: &str = "/home";
const SESSIONS: &str = "/run/user";
const PRINTS: &str = "/var/lib/fprint";
const NEXT: &str = "/var/lib/solanum/next-person";
const ADMINS: &str = "sudo";
const GROUPS: &str = "video";
const FIRST: u32 = 1000;
const ENDS: u32 = 60_000;
const SHUT: [&str; 2] = ["nologin", "false"];
const LONGEST: usize = 32;
const STRONG: usize = 12;
const TRIES: usize = 3;
const MOST: u64 = 4 << 20;

pub type Run<'a> = &'a dyn Fn(&str, &[&str], Option<&str>) -> Result<(), String>;
pub type Ask<'a> = &'a dyn Fn(&str) -> Option<String>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub login: String,
    pub name: String,
    pub id: u32,
    pub group: u32,
    pub home: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Book {
    pub people: Vec<Person>,
    pub admins: Vec<String>,
    pub able: Vec<String>,
}

pub struct Computer<'a> {
    pub root: &'a Path,
    pub run: Run<'a>,
    pub shut: &'a dyn Fn(&Path) -> io::Result<()>,
    pub mounts: Vec<Mount>,
    pub today: i64,
}

impl Person {
    pub fn is_someone(&self) -> bool {
        (FIRST..ENDS).contains(&self.id)
    }

    pub fn label(&self) -> &str {
        match self.name.as_str() {
            "" => &self.login,
            name => name,
        }
    }
}

pub fn logins_in(passwd: &str) -> Vec<Person> {
    let person = |line: &str| {
        let fields: Vec<&str> = line.split(':').collect();
        let [login, _, id, group, words, home, shell] = fields[..] else {
            return None;
        };
        let id: u32 = id.parse().ok()?;
        let shell = shell.rsplit('/').next().unwrap_or(shell);
        (!SHUT.contains(&shell)).then(|| Person {
            login: login.to_string(),
            name: account::name_in(words),
            id,
            group: group.parse().unwrap_or(id),
            home: PathBuf::from(home),
        })
    };
    passwd.lines().filter_map(person).collect()
}

pub fn people_in(passwd: &str) -> Vec<Person> {
    let logins = logins_in(passwd).into_iter();
    logins.filter(Person::is_someone).collect()
}

pub fn admins_in(group: &str, people: &[Person]) -> Vec<String> {
    let line = group.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        let [ADMINS, _, id, members] = fields[..] else {
            return None;
        };
        let members: Vec<&str> = members.split(',').collect();
        Some((id.parse::<u32>().ok()?, members))
    });
    let Some((id, members)) = line else {
        return Vec::new();
    };
    let admin = |person: &&Person| person.group == id || members.contains(&person.login.as_str());
    let admins = people.iter().filter(admin);
    admins.map(|person| person.login.clone()).collect()
}

pub fn able_in(shadow: &str, today: i64) -> Vec<String> {
    let able = |line: &str| {
        let fields: Vec<&str> = line.split(':').collect();
        let (login, password) = (*fields.first()?, *fields.get(1)?);
        let ends = fields.get(7).and_then(|day| day.parse::<i64>().ok());
        let set = !password.is_empty() && !password.starts_with(['!', '*']);
        (set && ends.is_none_or(|day| day > today)).then(|| login.to_string())
    };
    shadow.lines().filter_map(able).collect()
}

impl Book {
    pub fn person(&self, login: &str) -> Result<&Person, String> {
        let found = self.people.iter().find(|person| person.login == login);
        found.ok_or_else(|| t("There's no one named %s on this computer", &[&login]))
    }

    pub fn admin(&self, login: &str) -> bool {
        self.admins.iter().any(|admin| admin == login)
    }

    pub fn others_stay(&self, login: &str) -> Result<(), String> {
        if self.admins.is_empty() {
            let words = "Who can administer this computer can't be told, so nothing changed";
            return Err(t(words, &[]));
        }
        let stays = |admin: &String| admin != login && self.able.contains(admin);
        if !self.admin(login) || self.admins.iter().any(stays) {
            return Ok(());
        }
        let words = "%s is the only administrator who can log in, so nothing changed";
        Err(t(words, &[&login]))
    }
}

pub fn login_ok(login: &str) -> Result<(), String> {
    let small = |byte: u8| byte.is_ascii_lowercase();
    let plain = |byte: u8| small(byte) || byte.is_ascii_digit() || b"_-".contains(&byte);
    let first = login.bytes().next().is_some_and(small);
    if first && login.len() <= LONGEST && login.bytes().all(plain) {
        return Ok(());
    }
    let words =
        "An account's name starts with a small letter, then up to 31 small letters, digits, - or _";
    Err(t(words, &[]))
}

pub fn weakness(password: &str) -> Option<String> {
    let sign = |letter: char| !letter.is_alphanumeric() && !letter.is_whitespace();
    let words = if password.contains(char::is_control) {
        "The password can't have a tab or a line break in it"
    } else if password.chars().count() < STRONG {
        return Some(t("The password needs at least %d characters", &[&STRONG]));
    } else if !password.contains(char::is_uppercase) {
        "The password needs a capital letter"
    } else if !password.contains(sign) {
        "The password needs a sign, such as ! or #"
    } else {
        return None;
    };
    Some(t(words, &[]))
}

pub fn chosen(whose: &str, ask: Ask) -> Option<String> {
    let words = "A password for %s: at least 12 characters, with a capital letter and a sign";
    let mut words = t(words, &[&whose]);
    for _ in 0..TRIES {
        let password = ask(&words)?;
        if let Some(why) = weakness(&password) {
            words = t("%s\nType another", &[&why]);
            continue;
        }
        if ask(&t("The same password once more", &[]))? == password {
            return Some(password);
        }
        words = t("The two weren't the same\nType the password again", &[]);
    }
    None
}

fn gone(done: io::Result<()>, path: &Path) -> Option<String> {
    match done {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Some(t("%s stays: %s", &[&path.display(), &error]))
        }
        _ => None,
    }
}

fn begun(home: &Path, info: &std::fs::Metadata) -> bool {
    let empty = std::fs::read_dir(home).is_ok_and(|mut inside| inside.next().is_none());
    info.is_dir() && info.uid() == 0 && empty
}

impl Computer<'_> {
    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    fn read(&self, path: &str) -> Result<String, String> {
        fs::read_text(&self.at(path), MOST)
            .map_err(|error| t("%s couldn't be read: %s", &[&path, &error]))
    }

    pub fn book(&self) -> Result<Book, String> {
        let people = people_in(&self.read(PASSWD)?);
        Ok(Book {
            admins: admins_in(&self.read(GROUP)?, &people),
            able: able_in(&self.read(SHADOW)?, self.today),
            people,
        })
    }

    fn home(&self, person: &Person) -> Result<PathBuf, String> {
        let usual = Path::new(HOMES).join(&person.login);
        let home = self.at(&usual.display().to_string());
        let theirs = match home.symlink_metadata() {
            Ok(info) if begun(&home, &info) => !self.book()?.able.contains(&person.login),
            Ok(info) => info.is_dir() && info.uid() == person.id,
            Err(error) => error.kind() == io::ErrorKind::NotFound,
        };
        if person.home != usual || !theirs {
            let words = "%s isn't a home of %s's own in /home, so its files can't be deleted here";
            return Err(t(words, &[&person.home.display(), &person.login]));
        }
        let inside = |mount: &&Mount| Path::new(&mount.at).starts_with(&usual);
        match self.mounts.iter().find(inside) {
            Some(mount) => {
                let words = "%s is mounted in it, so %s's files can't be deleted here";
                Err(t(words, &[&mount.at, &person.login]))
            }
            None => Ok(home),
        }
    }

    pub fn add(&self, login: &str, kind: &str, name: &str, password: &str) -> Result<(), String> {
        login_ok(login)?;
        if !name.is_empty() {
            account::name_ok(name)?;
        }
        if let Some(why) = weakness(password) {
            return Err(why);
        }
        if self.book()?.person(login).is_ok() {
            let words = "There's someone named %s already. If adding them was cut short and they can't log in, remove them and add them again";
            return Err(t(words, &[&login]));
        }
        let home = self.at(HOMES).join(login);
        if home.symlink_metadata().is_ok() {
            let words = "%s/%s is there already, so move it away or choose another name";
            return Err(t(words, &[&HOMES, &login]));
        }
        let next = self.next().map(|next| next.to_string());
        let mut args = vec!["--disabled-password", "--comment", name];
        if let Some(next) = &next {
            args.extend(["--firstuid", next]);
        }
        args.extend(["--", login]);
        (self.run)("adduser", &args, None)?;
        let groups = match kind {
            STANDARD => GROUPS.to_string(),
            _ => format!("{ADMINS},{GROUPS}"),
        };
        let done = (self.run)("usermod", &["-aG", &groups, "--", login], None)
            .and_then(|()| self.set_password(login, password));
        done.map_err(|why| match (self.run)("deluser", &[login], None) {
            Ok(()) => match gone(std::fs::remove_dir_all(&home), &home) {
                None => why,
                Some(more) => format!("{why}; {more}"),
            },
            Err(more) => format!("{why}; {more}"),
        })
    }

    fn next(&self) -> Option<u32> {
        let text = fs::read_text(&self.at(NEXT), MOST).ok()?;
        let next = text.trim().parse::<u32>().ok();
        next.filter(|next| (FIRST..ENDS).contains(next))
    }

    fn never_again(&self, number: u32) -> Result<(), String> {
        let next = self.next().unwrap_or(FIRST).max(number + 1);
        let path = self.at(NEXT);
        let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        let done = folder.and_then(|()| fs::install(&path, format!("{next}\n").as_bytes(), 0o644));
        done.map_err(|error| {
            let words = "The next person added may get their number, and with it what they left outside /home: %s";
            t(words, &[&error])
        })
    }

    fn set_password(&self, login: &str, password: &str) -> Result<(), String> {
        (self.run)("chpasswd", &[], Some(&format!("{login}:{password}\n")))
    }

    pub fn password(&self, login: &str, password: &str) -> Result<(), String> {
        self.book()?.person(login)?;
        match weakness(password) {
            Some(why) => Err(why),
            None => self.set_password(login, password),
        }
    }

    pub fn admin(&self, caller: &str, login: &str, on: &str) -> Result<(), String> {
        let book = self.book()?;
        book.person(login)?;
        if on == YES {
            return (self.run)("usermod", &["-aG", ADMINS, "--", login], None);
        }
        if login == caller {
            let words = "You can't stop being an administrator yourself; another one can do it";
            return Err(t(words, &[]));
        }
        if on != NO || !book.admin(login) {
            return Err(t("%s isn't an administrator", &[&login]));
        }
        book.others_stay(login)?;
        (self.run)("gpasswd", &["-d", login, ADMINS], None)
    }

    pub fn may_remove(&self, caller: &str, login: &str, files: &str) -> Result<(), String> {
        let book = self.book()?;
        let person = book.person(login)?;
        if login == caller {
            let words = "You can't remove your own account; another administrator can";
            return Err(t(words, &[]));
        }
        if self.at(SESSIONS).join(person.id.to_string()).exists() {
            let words = "%s is logged in: remove the account once they've logged out";
            return Err(t(words, &[&login]));
        }
        book.others_stay(login)?;
        match files {
            DELETE => self.home(person).map(drop),
            _ => Ok(()),
        }
    }

    pub fn remove(&self, caller: &str, login: &str, files: &str) -> Result<Vec<String>, String> {
        self.may_remove(caller, login, files)?;
        let book = self.book()?;
        let person = book.person(login)?;
        let home = self.home(person);
        let reused = self.never_again(person.id).err();
        let mut problems = Vec::new();
        if let (Ok(home), DELETE) = (&home, files) {
            problems.extend(gone(std::fs::remove_dir_all(home), home));
        }
        (self.run)("deluser", &[login], None).map_err(|why| match files {
            DELETE => t("the files are gone, but the account stays: %s", &[&why]),
            _ => why,
        })?;
        problems.extend(self.forget(login));
        problems.extend(reused);
        match (home, files) {
            (Ok(_), DELETE) => {}
            (Ok(home), _) => problems.extend(gone((self.shut)(&home), &home)),
            (Err(_), _) => {
                let words = "%s stays as it is, since it isn't a home of theirs in /home";
                problems.push(t(words, &[&person.home.display()]));
            }
        }
        Ok(problems)
    }

    fn forget(&self, login: &str) -> Vec<String> {
        let prints = self.at(PRINTS).join(login);
        let files = [picture::ICONS, picture::USERS].map(|folder| self.at(folder).join(login));
        let mut problems: Vec<String> = Vec::new();
        problems.extend(gone(std::fs::remove_dir_all(&prints), &prints));
        for file in files {
            problems.extend(gone(std::fs::remove_file(&file), &file));
        }
        problems.extend(u2f::remove_from(&self.at(u2f::FILE), login).err());
        problems.extend(login::forget_from(&self.at(login::OURS), login).err());
        problems
    }
}
