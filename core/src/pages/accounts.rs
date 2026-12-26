use std::env;

use solanum_common::words::t;

use crate::here::on_path;
use crate::job::{self, Call};
use crate::json;
use crate::list::Item;
use crate::own::{Live, Own};
use crate::unlock::{self, FINGER, KEY, LOGIN, SUDO, way};
use crate::values::YES;
use crate::{account, login, root};

const READER: &str = "solanum-fingerprint";
const KEYS: &str = "solanum-security-key";
const LOCK: &str = "solanum-lock";
const SEATS: &str = "/org/freedesktop/DisplayManager/";
const MANAGER: &str = "org.freedesktop.DisplayManager";
const GREETER: &str = "org.freedesktop.DisplayManager.Seat.SwitchToGreeter";

pub const ROWS: &[Own] = &[
    Own {
        name: "accounts.name",
        here: || true,
        get: account::full,
        set: |name| {
            account::name_ok(name)?;
            root::run(account::VERB, &[name])
        },
        choices: None,
    },
    Own {
        name: "accounts.switch",
        here: || seat().is_some() && on_path(LOCK),
        get: || Ok(String::new()),
        set: |_| switch(),
        choices: None,
    },
    unlocks(
        "accounts.finger-sudo",
        || ready(FINGER, SUDO),
        || unlocking(FINGER, SUDO),
        |on| root::run(FINGER, &[SUDO, on]),
    ),
    unlocks(
        "accounts.finger-login",
        || ready(FINGER, LOGIN) && login::here(),
        || unlocking(FINGER, LOGIN),
        |on| root::run(FINGER, &[LOGIN, on]),
    ),
    unlocks(
        "accounts.key-sudo",
        || ready(KEY, SUDO),
        || unlocking(KEY, SUDO),
        |on| root::run(KEY, &[SUDO, on]),
    ),
    unlocks(
        "accounts.key-login",
        || ready(KEY, LOGIN) && login::here(),
        || unlocking(KEY, LOGIN),
        |on| root::run(KEY, &[LOGIN, on]),
    ),
];

const fn unlocks(
    name: &'static str,
    here: fn() -> bool,
    get: fn() -> Result<String, String>,
    set: fn(&str) -> Result<(), String>,
) -> Own {
    Own {
        name,
        here,
        get,
        set,
        choices: None,
    }
}

pub const LISTS: &[Live] = &[Live {
    name: "accounts.keys",
    here: || on_path(KEYS),
    read: keys,
    inside: None,
    act: |call: &Call| match call.action {
        "add" | "remove" => {
            let args = [call.action, "--events"];
            job::steps(&json::command(KEYS, &args), call.talk)
        }
        other => Err(t("%s has no %s", &[&KEYS, &other])),
    },
}];

fn ready(verb: &str, place: &str) -> bool {
    way(verb, place).is_some_and(|way| way.installed())
}

fn unlocking(verb: &str, place: &str) -> Result<String, String> {
    let on = unlock::now(verb, place)?;
    if on == YES {
        return Ok(on);
    }
    let (none, words) = match verb {
        FINGER => {
            let saved = json::from(READER, &["list", "--json"])?;
            let none = saved["fingers"].as_array().is_none_or(Vec::is_empty);
            (none, "No fingerprint is added yet")
        }
        _ => (keys()?.is_empty(), "No security key is added yet"),
    };
    if none { Err(t(words, &[])) } else { Ok(on) }
}

fn seat() -> Option<String> {
    let path = env::var("XDG_SEAT_PATH").ok()?;
    path.starts_with(SEATS).then_some(path)
}

fn switch() -> Result<(), String> {
    let words = "The login screen can't be reached from this session";
    let seat = seat().ok_or_else(|| t(words, &[]))?;
    job::plain(&json::command(LOCK, &[]), None)?;
    let args = [
        "call",
        "--system",
        "--dest",
        MANAGER,
        "--object-path",
        &seat,
        "--method",
        GREETER,
    ];
    job::plain(&json::command("gdbus", &args), None)
}

fn keys() -> Result<Vec<Item>, String> {
    let found = json::from(KEYS, &["list", "--json"])?;
    if found["keys"].as_u64().unwrap_or_default() == 0 {
        return Ok(Vec::new());
    }
    let item = Item::new("keys", &json::text(&found["words"]));
    Ok(vec![item])
}
