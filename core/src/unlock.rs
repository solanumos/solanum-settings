use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::lock;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;
use crate::stack::{Module, Said, lets_in, modules};
use crate::values::{NO, YES};

pub const FINGER: &str = "fingerprint";
pub const KEY: &str = "security-key";
pub const PLACES: &str = "sudo|login";
pub const ON: &str = "yes|no";
pub const SUDO: &str = "sudo";
pub const LOGIN: &str = "login";
pub const PROFILES: &str = "/usr/share/pam-configs";
pub const STACK: &str = "/etc/pam.d/common-auth";
const PROGRAM: &str = "/usr/sbin/pam-auth-update";
const LIBRARIES: &str = "/usr/lib";
const TYPES: [&str; 5] = [
    "auth",
    "account",
    "password",
    "session",
    "session-noninteractive",
];
const SAVED: &str = "/var/lib/pam";
const GATE: &str = "pam_succeed_if.so";
const PERMIT: &str = "pam_permit.so";
const DENY: &str = "pam_deny.so";
const SAID: [Said; 3] = [Said::Yes, Said::No, Said::Ignore];
const MANY: usize = 6;
const MODE: u32 = 0o644;
const MOST: u64 = 1 << 20;
const PATIENCE: u64 = 5 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Way {
    pub verb: &'static str,
    pub place: &'static str,
    pub profile: &'static str,
    pub module: &'static str,
    services: &'static str,
}

pub const WAYS: [Way; 4] = [
    Way {
        verb: FINGER,
        place: SUDO,
        profile: "solanum-finger-sudo",
        module: "pam_fprintd.so",
        services: "sudo:sudo-i",
    },
    Way {
        verb: FINGER,
        place: LOGIN,
        profile: "solanum-finger-login",
        module: "pam_fprintd.so",
        services: "sddm",
    },
    Way {
        verb: KEY,
        place: SUDO,
        profile: "solanum-key-sudo",
        module: "pam_u2f.so",
        services: "sudo:sudo-i",
    },
    Way {
        verb: KEY,
        place: LOGIN,
        profile: "solanum-key-login",
        module: "pam_u2f.so",
        services: "sddm",
    },
];

pub fn way(verb: &str, place: &str) -> Option<&'static Way> {
    let mut ways = WAYS.iter();
    ways.find(|way| way.verb == verb && way.place == place)
}

fn gate(module: &Module) -> Option<&str> {
    let ours = module.name == GATE && module.args.get(..3)? == ["quiet", "service", "in"];
    module.args.get(3).filter(|_| ours).map(String::as_str)
}

fn ours(modules: &[Module], at: usize) -> Option<&'static Way> {
    let services = gate(modules.get(at.checked_sub(1)?)?)?;
    let module = modules.get(at)?;
    WAYS.iter()
        .find(|way| way.services == services && way.module == module.name)
}

impl Way {
    pub fn on(&self, stack: &[Module]) -> bool {
        (0..stack.len()).any(|at| ours(stack, at) == Some(self))
    }

    pub fn everywhere(&self, stack: &[Module]) -> bool {
        let same = |at: &usize| stack[*at].name == self.module && ours(stack, *at).is_none();
        (0..stack.len()).any(|at| same(&at))
    }

    pub fn installed(&self) -> bool {
        let folders = std::fs::read_dir(LIBRARIES).into_iter().flatten().flatten();
        let mut folders = folders.map(|entry| entry.path().join("security").join(self.module));
        Path::new(PROGRAM).exists()
            && Path::new(PROFILES).join(self.profile).exists()
            && folders.any(|file| file.is_file())
    }
}

fn others(stacks: [&[Module]; 2]) -> Vec<String> {
    let mut names = BTreeSet::new();
    for stack in stacks {
        for at in 0..stack.len() {
            let gates = ours(stack, at + 1).is_some();
            let name = &stack[at].name;
            if ours(stack, at).is_none() && !gates && ![PERMIT, DENY].contains(&name.as_str()) {
                names.insert(name.clone());
            }
        }
    }
    names.into_iter().collect()
}

fn assignments(names: usize) -> Vec<Vec<Said>> {
    if names > MANY {
        return SAID.map(|said| vec![said; names]).to_vec();
    }
    (0..names).fold(vec![Vec::new()], |all, _| {
        let longer = all.iter().flat_map(|one: &Vec<Said>| {
            SAID.map(|said| one.iter().copied().chain([said]).collect::<Vec<Said>>())
        });
        longer.collect()
    })
}

struct Case<'a> {
    names: &'a [String],
    said: &'a [Said],
    ours: Said,
    service: &'a str,
}

impl Case<'_> {
    fn lets_in(&self, stack: &[Module]) -> bool {
        let answer = |module: &Module| {
            let at = stack.iter().position(|each| std::ptr::eq(each, module));
            let at = at.unwrap_or(stack.len());
            if ours(stack, at).is_some() {
                return self.ours;
            }
            if let Some(services) = gate(module).filter(|_| ours(stack, at + 1).is_some()) {
                let gated = services.split(':').any(|service| service == self.service);
                return if gated { Said::Yes } else { Said::No };
            }
            let known = self.names.iter().position(|name| *name == module.name);
            known.map_or(Said::No, |at| self.said[at])
        };
        lets_in(stack, &answer)
    }
}

pub fn only_adds(with: &[Module], without: &[Module]) -> bool {
    let names = others([with, without]);
    let services = ["sudo", "sudo-i", "sddm", "sshd"];
    assignments(names.len()).iter().all(|said| {
        services.iter().all(|service| {
            SAID.iter().all(|ours| {
                let names = &names;
                let case = Case {
                    names,
                    said,
                    ours: *ours,
                    service,
                };
                let asked = WAYS
                    .iter()
                    .any(|way| way.on(with) && way.services.split(':').any(|own| own == *service));
                let free = asked && *ours == Said::Yes;
                free || case.lets_in(with) == case.lets_in(without)
            })
        })
    })
}

pub fn takes_a_password(stack: &[Module]) -> bool {
    let unix = |module: &Module| match module.name.as_str() {
        "pam_unix.so" => Said::Yes,
        _ => Said::Ignore,
    };
    lets_in(stack, &unix) && !lets_in(stack, &|_| Said::No)
}

pub struct Stacks<'a> {
    pub root: &'a Path,
    pub update: &'a dyn Fn(&[&str]) -> Result<(), String>,
}

type Kept = Vec<(PathBuf, Option<Vec<u8>>)>;

impl Stacks<'_> {
    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    fn stack(&self) -> Result<Vec<Module>, String> {
        let path = self.at(STACK);
        let text = fs::read_text(&path, MOST)
            .map_err(|error| t("%s couldn't be read: %s", &[&path.display(), &error]))?;
        let words = "%s has a line Settings can't read, so it's left as it is";
        modules(&text).ok_or_else(|| t(words, &[&path.display()]))
    }

    fn keep(&self) -> Result<Kept, String> {
        let live = TYPES.map(|kind| self.at(&format!("/etc/pam.d/common-{kind}")));
        let saved = TYPES.iter().chain(&["seen"]);
        let saved = saved.map(|name| self.at(SAVED).join(name));
        let read = |path: PathBuf| match fs::read(&path, MOST) {
            Ok(data) => Ok((path, Some(data))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok((path, None)),
            Err(error) => Err(t("%s couldn't be read: %s", &[&path.display(), &error])),
        };
        live.into_iter().chain(saved).map(read).collect()
    }

    fn put_back(&self, kept: &Kept) -> Result<(), String> {
        for (path, data) in kept {
            let done = match data {
                Some(data) => fs::install(path, data, MODE),
                None => match std::fs::remove_file(path) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                    _ => Ok(()),
                },
            };
            done.map_err(|error| t("%s couldn't be put back: %s", &[&path.display(), &error]))?;
        }
        Ok(())
    }

    fn checked(&self, way: &Way, on: bool, before: &[Module]) -> Result<(), String> {
        let after = self.stack()?;
        if way.on(&after) != on {
            let words =
                "pam-auth-update left %s as it was, as it does once someone has changed it by hand";
            return Err(t(words, &[&STACK]));
        }
        let (with, without) = if on {
            (after.as_slice(), before)
        } else {
            (before, after.as_slice())
        };
        match only_adds(with, without) && takes_a_password(&after) {
            true => Ok(()),
            false => Err(t(
                "The password might not have worked any more, so nothing changed",
                &[],
            )),
        }
    }

    pub fn turn(&self, way: &Way, on: &str) -> Result<(), String> {
        let on = on == YES;
        let before = self.stack()?;
        if way.on(&before) == on {
            return Ok(());
        }
        if way.everywhere(&before) {
            let words = "Something else in %s lets it in everywhere, so change it there: sudo pam-auth-update";
            return Err(t(words, &[&STACK]));
        }
        if !takes_a_password(&before) {
            let words = "%s isn't as Debian makes it, so it's left as it is";
            return Err(t(words, &[&STACK]));
        }
        let kept = self.keep()?;
        let flag = if on { "--enable" } else { "--disable" };
        let done = (self.update)(&["--package", flag, way.profile]);
        let done = done.and_then(|()| self.checked(way, on, &before));
        done.map_err(|why| match self.put_back(&kept) {
            Ok(()) => why,
            Err(more) => format!("{why}; {more}"),
        })
    }
}

fn update(args: &[&str]) -> Result<(), String> {
    let limit = Limit::secs(PATIENCE).env("DEBIAN_FRONTEND", "noninteractive");
    let output = limit
        .capture(PROGRAM, args)
        .map_err(|error| t("%s didn't run: %s", &[&"pam-auth-update", &error]))?;
    match output.ok() {
        true => Ok(()),
        false => Err(outside::why("pam-auth-update", &output)),
    }
}

fn known(verb: &str, place: &str) -> Result<&'static Way, String> {
    way(verb, place).ok_or_else(|| t("%s can't %s", &[&place, &verb]))
}

pub fn change(verb: &str, place: &str, on: &str) -> Result<(), String> {
    let way = known(verb, place)?;
    if on == YES && !way.installed() {
        return Err(t("%s isn't installed", &[&way.module]));
    }
    let _held = lock::changing("settings").map_err(|error| error.to_string())?;
    let stacks = Stacks {
        root: Path::new("/"),
        update: &update,
    };
    stacks.turn(way, on)
}

pub fn now(verb: &str, place: &str) -> Result<String, String> {
    let way = known(verb, place)?;
    let text = fs::read_text(Path::new(STACK), MOST)
        .map_err(|error| t("%s couldn't be read: %s", &[&STACK, &error]))?;
    let stack = modules(&text).unwrap_or_default();
    let on = way.on(&stack) || way.everywhere(&stack);
    Ok(if on { YES } else { NO }.to_string())
}
