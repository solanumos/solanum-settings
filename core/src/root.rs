use solanum_common::events::{Events, Kind};
use solanum_common::privilege;
use solanum_common::words::t;

use crate::job::{self, Talk};
use crate::{aside, battery, computer, xkb};

pub const HELPER: &str = "settings";
pub const KEYBOARD: &str = "keyboard";
pub const VERBS: [&str; 4] = ["time-zone", "keyboard", "keyboard-variant", "battery-limit"];

fn unknown(verb: &str) -> String {
    t("settings-helper has no verb %s", &[&verb])
}

pub fn value(verb: &str) -> Result<String, String> {
    match verb {
        "time-zone" => computer::zone(),
        "keyboard" => Ok(computer::shown()?.0),
        "keyboard-variant" => Ok(computer::shown()?.1),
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
        "keyboard-variant" => computer::variants_ok(value, &computer::shown()?.0),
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

fn start(verb: &str, args: &[&str]) -> Result<Events, String> {
    let helper = privilege::root(HELPER).verb(verb, args);
    let aside = aside::step();
    let events = helper
        .run()
        .map_err(|error| t("settings-helper didn't start: %s", &[&error]))?;
    if let Some(aside) = aside {
        aside.until_asked(events.id());
    }
    Ok(events)
}

pub fn steps(verb: &str, args: &[&str], talk: &Talk) -> Result<(), String> {
    job::follow(start(verb, args)?, talk)
}

pub fn run(verb: &str, args: &[&str]) -> Result<(), String> {
    fed(verb, args, &[])
}

pub fn fed(verb: &str, args: &[&str], answers: &[String]) -> Result<(), String> {
    let mut events = start(verb, args)?;
    let mut said = Vec::new();
    let mut answers = answers.iter();
    while let Some(event) = events.next() {
        if event.kind.asks() {
            match answers.next() {
                Some(answer) => drop(events.answer(answer)),
                None => events.stop(),
            }
        } else if event.kind == Kind::Fail {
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
