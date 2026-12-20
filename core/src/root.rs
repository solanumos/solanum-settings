use solanum_common::events::Kind;
use solanum_common::privilege;
use solanum_common::words::t;

use crate::{battery, computer, job, xkb};

pub const HELPER: &str = "settings";
pub const KEYBOARD: &str = "keyboard";
pub const VERBS: [&str; 4] = ["time-zone", "keyboard", "keyboard-variant", "battery-limit"];

fn unknown(verb: &str) -> String {
    t("settings-helper has no verb %s", &[&verb])
}

pub fn value(verb: &str) -> Result<String, String> {
    match verb {
        "time-zone" => computer::zone(),
        "keyboard" => computer::keyboard("XKBLAYOUT"),
        "keyboard-variant" => computer::keyboard("XKBVARIANT"),
        "battery-limit" => battery::limit(),
        _ => Err(unknown(verb)),
    }
}

pub fn here(verb: &str) -> bool {
    verb != "battery-limit" || battery::limited()
}

pub fn allows(verb: &str, value: &str) -> Result<(), String> {
    match verb {
        "time-zone" => computer::zone_ok(value),
        "keyboard" => computer::layouts_ok(value),
        "keyboard-variant" => computer::variants_ok(value, &computer::keyboard("XKBLAYOUT")?),
        "battery-limit" => battery::limit_ok(value),
        _ => Err(unknown(verb)),
    }
}

pub fn set(verb: &str, value: &str) -> Result<(), String> {
    allows(verb, value)?;
    run(verb, &[value])?;
    match verb {
        KEYBOARD => xkb::settle(),
        _ => Ok(()),
    }
}

pub fn run(verb: &str, args: &[&str]) -> Result<(), String> {
    let mut events = privilege::root(HELPER)
        .verb(verb, args)
        .run()
        .map_err(|error| t("settings-helper didn't start: %s", &[&error]))?;
    let mut said = Vec::new();
    for event in events.by_ref() {
        if event.kind == Kind::Fail {
            said.push(event.text);
        }
    }
    let ending = events.end();
    match (ending.ok(), said.is_empty()) {
        (true, _) => Ok(()),
        (false, true) => Err(job::ended(&ending)),
        (false, false) => Err(said.join("; ")),
    }
}
