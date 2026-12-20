use std::env;

use solanum_common::words::t;

use crate::here::on_path;
use crate::job::{self, Call};
use crate::json;
use crate::list::Item;
use crate::own::{Live, Own};
use crate::{account, root};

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
];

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
