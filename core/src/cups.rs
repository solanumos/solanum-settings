use std::collections::HashMap;

use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::clock;
use crate::here::on_path;
use crate::outside::why;
use crate::root;

pub const VERB: &str = "printer";
pub const ACTIONS: &str = "add|remove|pause|resume|cancel";
pub const NAMES: &str = "[A-Za-z0-9][A-Za-z0-9_.-]{0,136}";
pub const ADDRESSES: &str = r"ipps?://[A-Za-z0-9._~%:\[\]/?=&+-]{1,240}";
const ADMIN: &str = "/usr/sbin/lpadmin";
const ENABLE: &str = "/usr/sbin/cupsenable";
const DISABLE: &str = "/usr/sbin/cupsdisable";
const CANCEL: &str = "/usr/bin/cancel";
const GROUP: &str = "lpadmin";
const RUNNING: &str = "scheduler is running";
const NAMELESS: &str = "Printer";
const LONGEST: usize = 60;
const PATIENCE: u64 = 10;
const LOOKING: u64 = 30;
const CHANGING: u64 = 2 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Ready,
    Printing,
    Paused,
}

#[derive(Clone, Debug)]
pub struct Printer {
    pub name: String,
    pub state: State,
    pub address: String,
    pub usual: bool,
}

#[derive(Clone, Debug)]
pub struct Job {
    pub id: String,
    pub owner: String,
    pub bytes: u64,
    pub when: String,
}

#[derive(Clone, Debug)]
pub struct Found {
    pub name: String,
    pub queue: String,
    pub address: String,
}

pub struct Now {
    pub printers: Vec<Printer>,
    pub jobs: Vec<Job>,
}

pub fn here() -> bool {
    on_path("lpstat") && on_path(ADMIN)
}

fn said(seconds: u64, program: &str, args: &[&str]) -> Result<String, String> {
    let output = Limit::secs(seconds)
        .env("LC_ALL", "C")
        .capture(program, args);
    let output = output.map_err(|error| t("%s didn't run: %s", &[&program, &error]))?;
    Ok(output.text())
}

fn printer(line: &str) -> Option<(String, State)> {
    let (name, rest) = line.strip_prefix("printer ")?.split_once(' ')?;
    let state = match rest {
        _ if rest.contains("now printing") => State::Printing,
        _ if rest.starts_with("disabled") => State::Paused,
        _ => State::Ready,
    };
    Some((name.to_string(), state))
}

fn when(words: &[&str]) -> String {
    let told = match words {
        [_, month, day, hour, _] => clock::told(month, day, hour),
        _ => None,
    };
    told.unwrap_or_else(|| words.join(" "))
}

fn job(line: &str) -> Option<Job> {
    let mut words = line.split_whitespace();
    let (id, owner, bytes) = (words.next()?, words.next()?, words.next()?);
    let (_, number) = id.rsplit_once('-')?;
    number.parse::<u32>().ok()?;
    Some(Job {
        id: id.to_string(),
        owner: owner.to_string(),
        bytes: bytes.parse().ok()?,
        when: when(&words.collect::<Vec<_>>()),
    })
}

impl Now {
    pub fn read() -> Result<Now, String> {
        let text = said(PATIENCE, "lpstat", &["-r", "-d", "-v", "-p", "-o"])?;
        if !text.lines().any(|line| line == RUNNING) {
            return Err(t(
                "The printing service isn't running. `sudo systemctl start cups` starts it",
                &[],
            ));
        }
        let after = |start: &str| text.lines().find_map(|line| line.split_once(start));
        let usual = after("default destination: ").map_or("", |(_, name)| name.trim());
        let address = |name: &str| {
            let found = after(&format!("device for {name}: "));
            found.map_or(String::new(), |(_, address)| address.trim().to_string())
        };
        let printers = text.lines().filter_map(printer);
        let printers = printers.map(|(name, state)| Printer {
            usual: name == usual,
            address: address(&name),
            name,
            state,
        });
        Ok(Now {
            printers: printers.collect(),
            jobs: text.lines().filter_map(job).collect(),
        })
    }

    fn has(&self, name: &str) -> bool {
        self.printers.iter().any(|printer| printer.name == name)
    }

    fn at(&self, address: &str) -> Option<&str> {
        let mut there = self.printers.iter();
        let there = there.find(|printer| printer.address == address)?;
        Some(&there.name)
    }

    fn job(&self, id: &str) -> Option<&Job> {
        self.jobs.iter().find(|job| job.id == id)
    }

    fn free(&self, queue: &str) -> String {
        let more = (2..100).map(|number| format!("{queue}_{number}"));
        let mut names = std::iter::once(queue.to_string()).chain(more);
        let free = names.find(|name| !self.has(name));
        free.unwrap_or_else(|| queue.to_string())
    }
}

fn pairs(text: &str) -> HashMap<String, String> {
    let mut found = HashMap::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let (key, after) = rest.split_at(rest.find([' ', '=']).unwrap_or(rest.len()));
        let (value, after) = match after.strip_prefix("='") {
            Some(quoted) => quoted.split_once("' ").unwrap_or((quoted, "")),
            None => match after.strip_prefix('=') {
                Some(value) => value.split_once(' ').unwrap_or((value, "")),
                None => ("", after),
            },
        };
        found.insert(key.to_string(), value.trim_end_matches('\'').to_string());
        rest = after.trim_start();
    }
    found
}

pub fn options(name: &str) -> HashMap<String, String> {
    pairs(&said(PATIENCE, "lpoptions", &["-p", name]).unwrap_or_default())
}

pub fn ink(options: &HashMap<String, String>) -> Vec<(String, u8)> {
    let all = |key: &str| options.get(key).map_or("", String::as_str).split(',');
    let pairs = all("marker-names").zip(all("marker-levels"));
    let known = pairs.filter_map(|(name, level)| {
        let level = level.trim().parse().ok().filter(|level| *level <= 100);
        let name = name.trim().trim_matches('"');
        (!name.is_empty()).then_some((name.to_string(), level?))
    });
    known.collect()
}

pub fn papers(name: &str) -> (String, Vec<String>) {
    let text = said(PATIENCE, "lpoptions", &["-p", name, "-l"]).unwrap_or_default();
    let line = text.lines().find_map(|line| {
        let (key, values) = line.split_once(':')?;
        (key.split('/').next() == Some("PageSize")).then_some(values)
    });
    let words = line.unwrap_or_default().split_whitespace();
    let words: Vec<&str> = words.filter(|word| !word.contains("Custom")).collect();
    let chosen = words.iter().find_map(|word| word.strip_prefix('*'));
    let sizes = words.iter().map(|word| word.trim_start_matches('*'));
    (
        chosen.unwrap_or_default().to_string(),
        sizes.map(str::to_string).collect(),
    )
}

fn address_ok(address: &str) -> bool {
    let start = ["ipp://", "ipps://"].into_iter();
    let rest = start.filter_map(|start| address.strip_prefix(start)).next();
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"._~%:[]/?=&+-".contains(&byte);
    rest.is_some_and(|rest| {
        rest.len() <= 240
            && rest.bytes().all(plain)
            && !rest.starts_with(['/', ':', '?'])
            && !rest.is_empty()
    })
}

fn host(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let host = match rest.strip_prefix('[') {
        Some(rest) => rest.split(']').next(),
        None => rest.split(['/', ':', '?']).next(),
    };
    host.unwrap_or(rest)
}

pub fn near(address: &str) -> Option<&str> {
    let host = host(address);
    Some(host).filter(|host| !["localhost", "127.0.0.1", "::1"].contains(host))
}

fn stem(address: &str) -> &str {
    near(address).map_or(NAMELESS, |host| host.trim_end_matches(".local"))
}

pub fn address(typed: &str) -> Result<String, String> {
    let typed = typed.trim();
    let name = |byte: u8| byte.is_ascii_alphanumeric() || b".:-".contains(&byte);
    let whole = if !typed.is_empty() && typed.bytes().all(name) {
        format!("ipp://{typed}/ipp/print")
    } else {
        typed.to_string()
    };
    if address_ok(&whole) {
        return Ok(whole);
    }
    let words = "A printer's address is its name on the network, such as printer.local, or starts with ipp:// or ipps://, not %s";
    Err(t(words, &[&typed]))
}

pub fn queue(name: &str) -> String {
    let plain = |letter: char| {
        if letter.is_ascii_alphanumeric() {
            letter
        } else {
            '_'
        }
    };
    let name: String = name.chars().map(plain).take(LONGEST).collect();
    let words: Vec<&str> = name.split('_').filter(|word| !word.is_empty()).collect();
    if words.is_empty() {
        return NAMELESS.to_string();
    }
    words.join("_")
}

pub fn look() -> Result<Vec<Found>, String> {
    let each = "{service_name}\t{service_uri}";
    let args = ["-T", "4", "--exec", "echo", each, ";"];
    let mut found: Vec<Found> = Vec::new();
    for line in said(LOOKING, "ippfind", &args)?.lines() {
        let (name, address) = line.trim().split_once('\t').unwrap_or(("", line.trim()));
        let name = match name {
            "" => stem(address),
            name => name,
        };
        let queue = queue(name);
        let again = |each: &Found| each.queue == queue || each.address == address;
        if address_ok(address) && !found.iter().any(again) {
            found.push(Found {
                name: name.to_string(),
                address: address.to_string(),
                queue,
            });
        }
    }
    Ok(found)
}

fn command<'a>(args: &[&'a str]) -> Option<Vec<&'a str>> {
    Some(match args {
        ["add", name, address] => {
            vec![ADMIN, "-p", name, "-E", "-v", address, "-m", "everywhere"]
        }
        ["remove", name] => vec![ADMIN, "-x", name],
        ["pause", name] => vec![DISABLE, name],
        ["resume", name] => vec![ENABLE, name],
        ["cancel", job] => vec![CANCEL, job],
        _ => return None,
    })
}

fn fits(now: &Now, args: &[&str]) -> Result<(), String> {
    match args {
        ["add", name, _] if now.has(name) => Err(t("There's a printer called %s already", &[name])),
        ["add", _, address] => match now.at(address) {
            Some(name) => Err(t("The printer there is %s already", &[&name])),
            None => Ok(()),
        },
        ["cancel", id] if now.job(id).is_none() => Err(t("%s isn't waiting to print", &[id])),
        ["cancel", _] => Ok(()),
        [_, name] if !now.has(name) => Err(t("There's no printer called %s", &[name])),
        _ => Ok(()),
    }
}

pub fn change(args: &[&str]) -> Result<(), String> {
    let command = command(args);
    let command = command.ok_or_else(|| t("%s isn't done that way", &[&args.join(" ")]))?;
    fits(&Now::read()?, args)?;
    let output = Limit::secs(CHANGING)
        .capture(command[0], &command[1..])
        .map_err(|error| t("%s didn't run: %s", &[&command[0], &error]))?;
    if output.ok() {
        Ok(())
    } else {
        Err(why(command[0], &output))
    }
}

fn allowed(now: &Now, args: &[&str]) -> bool {
    let groups = said(PATIENCE, "id", &["-nG"]).unwrap_or_default();
    let owner = std::env::var("USER").unwrap_or_default();
    let own = |id: &str| now.job(id).is_some_and(|job| job.owner == owner);
    groups.split_whitespace().any(|group| group == GROUP)
        || matches!(args, ["cancel", id] if own(id))
}

pub fn ask(args: &[&str]) -> Result<(), String> {
    let now = Now::read()?;
    fits(&now, args)?;
    if allowed(&now, args) {
        change(args)
    } else {
        root::run(VERB, args)
    }
}

pub fn add(name: &str, address: &str) -> Result<(), String> {
    let free = Now::read()?.free(&queue(name));
    ask(&["add", &free, address])
}

pub fn add_at(typed: &str) -> Result<(), String> {
    let address = address(typed)?;
    add(stem(&address), &address)
}
