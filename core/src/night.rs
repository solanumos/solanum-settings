use std::os::unix::process::CommandExt;
use std::process::Command;

use solanum_common::config::Conf;
use solanum_common::words::t;

use crate::{bedtime, clock, place, programs, units};

const FILE: &str = "night.conf";
pub const PROGRAM: &str = "wlsunset";
const UNIT: &str = "solanum-night.service";
const ON: &str = "on";
pub const FROM: &str = "from";
pub const TO: &str = "to";
const FADE: &str = "1800";
const DAYLIGHT: u64 = 6500;
const WARMEST: u64 = 1000;

fn conf() -> Conf {
    Conf::load("settings", FILE)
}

fn fits(from: &str, to: &str) -> Result<(), String> {
    match (clock::minutes(from), clock::minutes(to)) {
        (Some(start), Some(end)) if start > end => Ok(()),
        _ => Err(t(
            "Night light comes on before midnight and goes off after it, so not from %s to %s",
            &[&from, &to],
        )),
    }
}

pub fn hour(key: &str) -> Result<String, String> {
    let conf = conf();
    let hour = conf.text(key).map(str::to_string);
    hour.ok_or_else(|| t("%s has no hours for night light", &[&FILE]))
}

pub fn hour_ok(key: &str, value: &str) -> Result<(), String> {
    match key {
        FROM => fits(value, &hour(TO)?),
        _ => fits(&hour(FROM)?, value),
    }
}

pub fn set_hour(key: &str, value: &str) -> Result<(), String> {
    hour_ok(key, value)?;
    keep(key, value)
}

fn keep(key: &str, value: &str) -> Result<(), String> {
    conf()
        .set(key, value)
        .map_err(|error| t("%s couldn't be changed: %s", &[&FILE, &error]))
}

fn hours() -> Result<Vec<String>, String> {
    let (from, to) = (hour(FROM)?, hour(TO)?);
    fits(&from, &to)?;
    Ok(["-S", &to, "-s", &from, "-d", FADE]
        .map(str::to_string)
        .to_vec())
}

fn abed() -> bool {
    bedtime::now().is_some_and(|bedtime| bedtime.warm)
}

pub fn args() -> Result<Vec<String>, String> {
    let conf = conf();
    let warmth = conf.number("warmth", WARMEST..=DAYLIGHT - 1);
    let warmth = warmth.ok_or_else(|| t("%s has no warmth for night light", &[&FILE]))?;
    let when = conf.text("when").filter(|_| !abed()).unwrap_or_default();
    let place = place::here().ok().filter(|_| when == "sun");
    let (day, more) = match (when, place) {
        (_, Some(place)) => {
            let (latitude, longitude) = (place.latitude.to_string(), place.longitude.to_string());
            let place = ["-l", &latitude, "-L", &longitude];
            (DAYLIGHT, place.map(str::to_string).to_vec())
        }
        ("sun" | "times", None) => (DAYLIGHT, hours()?),
        _ => (warmth + 1, Vec::new()),
    };
    let (warmth, day) = (warmth.to_string(), day.to_string());
    let mut args = ["-t", &warmth, "-T", &day].map(str::to_string).to_vec();
    args.extend(more);
    Ok(args)
}

pub fn start() -> Result<(), String> {
    if conf().yes(ON) != Some(true) && !abed() {
        return Ok(());
    }
    let error = Command::new(PROGRAM).args(args()?).exec();
    Err(t("%s didn't start: %s", &[&PROGRAM, &error]))
}

pub fn on() -> bool {
    programs::running(PROGRAM)
}

pub fn switch(on: bool) -> Result<(), String> {
    if on {
        args()?;
        keep(ON, "yes")?;
        units::restart(UNIT)?;
        return programs::wait(PROGRAM, true);
    }
    keep(ON, "no")?;
    let stopped = units::stop(UNIT);
    programs::stop(PROGRAM)?;
    stopped
}
