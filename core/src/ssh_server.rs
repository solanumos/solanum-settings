use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};

use solanum_common::events::{self, Answer, Event, Kind};
use solanum_common::fs;
use solanum_common::lock;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::people::{PASSWD, Person, SHADOW, able_in, logins_in};
use crate::values::{NO, YES};
use crate::{accounts, clock, firewall, outside};

pub mod keys;
pub mod rules;

pub const VERB: &str = "ssh-policy";
pub const POLICIES: &str = "yes|no|keys|passwords";
pub const KEYS: &str = "keys";
pub const PASSWORDS: &str = "passwords";
pub const RULES: &str = "/etc/ssh/sshd_config.d/50-solanum.conf";
pub const ONLY_KEYS: &str = "PasswordAuthentication no\nKbdInteractiveAuthentication no\n";
const UNIT: &str = "/usr/lib/systemd/system/ssh.service";
const SOCKET_UNIT: &str = "/usr/lib/systemd/system/ssh.socket";
const SERVER: &str = "ssh.service";
const SOCKET: &str = "ssh.socket";
const SYSTEMCTL: &str = "/usr/bin/systemctl";
const SSHD: &str = "/usr/sbin/sshd";
const RUNS: &str = "/run/sshd";
const ROOT: &str = "root";
const FROM_HERE: &str = "host=localhost,addr=127.0.0.1,laddr=127.0.0.1,lport=22,rdomain=";
const AS_KEYS_ALONE: [&str; 4] = [
    "-o",
    "PasswordAuthentication=no",
    "-o",
    "KbdInteractiveAuthentication=no",
];
const TRUSTED: &str = "ssh";
const USUAL: &str = "22/tcp";
const MODE: u32 = 0o644;
const MOST: u64 = 1 << 20;
const PATIENCE: u64 = 60;
const DAY: i64 = 24 * 60 * 60;

pub type Said<'a> = &'a dyn Fn(&str, &[&str]) -> Result<String, String>;

pub struct Server<'a> {
    pub root: &'a Path,
    pub run: Said<'a>,
    pub trust: &'a dyn Fn(&str) -> Result<(), String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Everyone {
    pub people: Vec<String>,
    pub still: Vec<String>,
    pub keyless: Vec<String>,
}

pub fn here() -> bool {
    Path::new(UNIT).exists()
}

fn units(first: &[&'static str], socket: bool) -> Vec<&'static str> {
    let sockets = [SOCKET].into_iter().filter(|_| socket);
    first
        .iter()
        .copied()
        .chain(sockets)
        .chain([SERVER])
        .collect()
}

pub fn ports(effective: &str) -> String {
    let ports = effective
        .lines()
        .filter_map(|line| line.strip_prefix("port "));
    let ports = ports.filter(|port| port.parse::<u16>().is_ok_and(|port| port > 0));
    let ports: Vec<String> = ports.map(|port| format!("{port}/tcp")).collect();
    match ports.is_empty() {
        true => USUAL.to_string(),
        false => ports.join(" "),
    }
}

fn also(why: String, undone: Result<(), String>) -> String {
    match undone {
        Ok(()) => why,
        Err(more) => format!("{why}; {more}"),
    }
}

impl Server<'_> {
    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    fn systemctl(&self, args: &[&str]) -> Result<(), String> {
        (self.run)(SYSTEMCTL, args).map(drop)
    }

    fn state(&self, verb: &str) -> bool {
        (self.run)(SYSTEMCTL, &[verb, "--quiet", SERVER]).is_ok()
    }

    fn effective(&self) -> Result<String, String> {
        std::fs::create_dir_all(self.at(RUNS))
            .map_err(|error| t("%s couldn't be made: %s", &[&RUNS, &error]))?;
        (self.run)(SSHD, &["-t"])?;
        (self.run)(SSHD, &["-T"])
    }

    pub fn serve(&self, on: &str) -> Result<(), String> {
        let socket = self.at(SOCKET_UNIT).exists();
        if on != YES {
            let stopped = self.systemctl(&units(&["disable", "--now"], socket));
            let shut = (self.trust)("");
            return match stopped {
                Ok(()) => shut,
                Err(why) => Err(also(why, shut)),
            };
        }
        let before = self.state("is-enabled");
        (self.trust)(&ports(&self.effective()?))?;
        let started = self.systemctl(&["enable", "--now", SERVER]);
        started.map_err(|why| match before {
            true => why,
            false => {
                let undone = self.systemctl(&["disable", SERVER]);
                also(also(why, undone), (self.trust)(""))
            }
        })
    }

    fn who(&self) -> Result<Vec<Person>, String> {
        let read = |file: &str| {
            fs::read_text(&self.at(file), MOST)
                .map_err(|error| t("%s couldn't be read: %s", &[&file, &error]))
        };
        let able = able_in(&read(SHADOW)?, clock::now() / DAY);
        let counts = |person: &Person| {
            person.login != ROOT && (person.is_someone() || able.contains(&person.login))
        };
        let people = logins_in(&read(PASSWD)?).into_iter().filter(counts);
        let root = Person {
            login: ROOT.to_string(),
            home: PathBuf::from("/root"),
            ..Person::default()
        };
        Ok(people.chain([root]).collect())
    }

    pub fn everyone(&self, over: &[&str]) -> Result<Everyone, String> {
        let mut found = Everyone::default();
        for person in self.who()? {
            if person.login.contains([',', '=']) {
                return Err(t("%s can't be asked about", &[&person.login]));
            }
            let from = format!("user={},{FROM_HERE}", person.login);
            let said = (self.run)(SSHD, &[&["-T", "-C", &from], over].concat())?;
            if person.login == ROOT && rules::value(&said, "permitrootlogin") != YES {
                continue;
            }
            if rules::lets_passwords_in(&said) {
                found.still.push(person.login.clone());
            } else if !keys::has(self.root, &person, &said) {
                found.keyless.push(person.login.clone());
            }
            found.people.push(person.login);
        }
        Ok(found)
    }

    pub fn left_out(&self) -> Result<Vec<String>, String> {
        self.effective()?;
        let after = self.everyone(&AS_KEYS_ALONE)?;
        if after.keyless.len() == after.people.len() {
            let words = "Nobody could log in: no one here has a key in ~/.ssh/authorized_keys yet";
            return Err(t(words, &[]));
        }
        Ok(after.keyless)
    }

    fn write(&self, rules: Option<&[u8]>) -> Result<(), String> {
        let path = self.at(RULES);
        let done = match rules {
            Some(rules) => path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| fs::install(&path, rules, MODE)),
            None => match std::fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        };
        done.map_err(|error| t("%s couldn't be changed: %s", &[&RULES, &error]))
    }

    fn shuts(&self) -> Result<Vec<String>, String> {
        let words = "Another file in /etc/ssh lets passwords in all the same, so nothing changed";
        if !rules::shut(&self.effective()?) {
            return Err(t(words, &[]));
        }
        let after = self.everyone(&[])?;
        match after.still.len() == after.people.len() {
            true => Err(t(words, &[])),
            false => Ok(after.still),
        }
    }

    fn follows(&self) -> Result<(), String> {
        match self.state("is-active") {
            true => self.systemctl(&["reload", SERVER]),
            false => Ok(()),
        }
    }

    fn after(&self, rules: Option<&[u8]>) -> Result<Vec<String>, String> {
        self.write(rules)?;
        let still = match rules {
            Some(_) => self.shuts()?,
            None => self.effective().map(|_| Vec::new())?,
        };
        self.follows().map(|()| still)
    }

    fn replaced(&self, rules: Option<&[u8]>) -> Result<Vec<String>, String> {
        let before = fs::read(&self.at(RULES), MOST).ok();
        let done = self.after(rules);
        done.map_err(|why| also(why, self.write(before.as_deref())))
    }

    pub fn keys_alone(&self, known: &[String]) -> Result<Vec<String>, String> {
        let left_out = self.left_out()?;
        if left_out.iter().any(|login| !known.contains(login)) {
            let words = "Someone else has no key now, so nothing changed: look again";
            return Err(t(words, &[]));
        }
        self.replaced(Some(ONLY_KEYS.as_bytes()))
    }

    pub fn passwords_too(&self) -> Result<(), String> {
        self.replaced(None).map(drop)
    }
}

fn said(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Limit::secs(PATIENCE)
        .capture(program, args)
        .map_err(|error| t("%s didn't run: %s", &[&program, &error]))?;
    match output.ok() {
        true => Ok(output.text()),
        false => Err(outside::why(program, &output)),
    }
}

pub fn now() -> Result<String, String> {
    let units = units(&["is-enabled"], Path::new(SOCKET_UNIT).exists());
    let output = Limit::secs(PATIENCE)
        .capture(SYSTEMCTL, &units)
        .map_err(|error| t("%s didn't run: %s", &[&"systemctl", &error]))?;
    let text = output.text();
    if text.trim().is_empty() {
        return Err(outside::why("systemctl", &output));
    }
    let on = text.lines().any(|state| state.trim() == "enabled");
    Ok(if on { YES } else { NO }.to_string())
}

pub fn accepted() -> Result<String, String> {
    let rules = fs::read_text(Path::new(RULES), MOST).unwrap_or_default();
    Ok(if rules == ONLY_KEYS { KEYS } else { PASSWORDS }.to_string())
}

fn server<'a>() -> Server<'a> {
    Server {
        root: Path::new("/"),
        run: &said,
        trust: &|ports| match ports.is_empty() || firewall::refreshes() {
            true => firewall::trust(TRUSTED, ports),
            false => Ok(()),
        },
    }
}

fn locked() -> Result<lock::Held, String> {
    lock::changing("settings").map_err(|error| error.to_string())
}

fn agreed(left_out: &[String]) -> bool {
    if left_out.is_empty() {
        return true;
    }
    let words = "No key works yet for %s, so without a password they couldn't log in over SSH. Take keys alone all the same?";
    let question = t(words, &[&left_out.join(", ")]);
    let go = t("Take keys alone", &[]);
    let asked = Event::new(Kind::Choose, &question).with(&[&go]);
    events::ask(&asked) == Answer::Given(go)
}

pub fn passes(block: &rules::Block) -> String {
    let words = "Match %s lets passwords in for those it names: %s, line %d";
    t(words, &[&block.words, &block.file, &block.line])
}

fn keys_alone() -> Result<(), Box<dyn Error>> {
    let server = server();
    let left_out = server.left_out()?;
    if !agreed(&left_out) {
        return Err(accounts::stopped());
    }
    let _held = locked()?;
    let still = server.keys_alone(&left_out)?;
    if !still.is_empty() {
        let words = t("Still let in with a password: %s", &[&still.join(", ")]);
        events::send(&Event::new(Kind::Warn, &words));
    }
    for block in rules::blocks(server.root) {
        events::send(&Event::new(Kind::Warn, &passes(&block)));
    }
    Ok(())
}

pub fn change(policy: &str) -> Result<(), Box<dyn Error>> {
    if policy == KEYS {
        return keys_alone();
    }
    let _held = locked()?;
    match policy {
        PASSWORDS => Ok(server().passwords_too()?),
        on => Ok(server().serve(on)?),
    }
}
