use std::io;
use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::lock;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::people::{PASSWD, people_in};
use crate::values::{NO, YES};
use crate::{firewall, outside};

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
const AUTHORIZED: [&str; 2] = [".ssh/authorized_keys", ".ssh/authorized_keys2"];
const TRUSTED: &str = "ssh";
const USUAL: &str = "22/tcp";
const MODE: u32 = 0o644;
const MOST: u64 = 1 << 20;
const PATIENCE: u64 = 60;

pub type Said<'a> = &'a dyn Fn(&str, &[&str]) -> Result<String, String>;

pub struct Server<'a> {
    pub root: &'a Path,
    pub run: Said<'a>,
    pub trust: &'a dyn Fn(&str) -> Result<(), String>,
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

    fn anyone_has_a_key(&self) -> bool {
        let people = fs::read_text(&self.at(PASSWD), MOST).unwrap_or_default();
        let key = |line: &str| {
            let line = line.trim();
            !line.is_empty() && !line.starts_with('#')
        };
        people_in(&people).iter().any(|person| {
            let home = self.at(&person.home.display().to_string());
            AUTHORIZED.iter().any(|file| {
                let text = fs::read_text(&home.join(file), MOST).unwrap_or_default();
                text.lines().any(key)
            })
        })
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

    fn follows(&self, only_keys: bool) -> Result<(), String> {
        let effective = self.effective()?;
        let says = |line: &str| effective.lines().any(|own| own.eq_ignore_ascii_case(line));
        let shut = says("passwordauthentication no") && says("kbdinteractiveauthentication no");
        if only_keys && !shut {
            let words =
                "Another file in /etc/ssh lets passwords in all the same, so nothing changed";
            return Err(t(words, &[]));
        }
        match self.state("is-active") {
            true => self.systemctl(&["reload", SERVER]),
            false => Ok(()),
        }
    }

    pub fn accept(&self, what: &str) -> Result<(), String> {
        let only_keys = what == KEYS;
        if only_keys && !self.anyone_has_a_key() {
            let words = "Nobody could log in: no one here has a key in ~/.ssh/authorized_keys yet";
            return Err(t(words, &[]));
        }
        let before = fs::read(&self.at(RULES), MOST).ok();
        self.write(only_keys.then_some(ONLY_KEYS.as_bytes()))?;
        self.follows(only_keys)
            .map_err(|why| also(why, self.write(before.as_deref())))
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

pub fn change(policy: &str) -> Result<(), String> {
    let _held = lock::changing("settings").map_err(|error| error.to_string())?;
    let server = Server {
        root: Path::new("/"),
        run: &said,
        trust: &|ports| match ports.is_empty() || firewall::refreshes() {
            true => firewall::trust(TRUSTED, ports),
            false => Ok(()),
        },
    };
    match policy {
        KEYS | PASSWORDS => server.accept(policy),
        on => server.serve(on),
    }
}
