use std::thread;
use std::time::Duration;

use solanum_common::words::t;

use crate::outside;

const PATIENCE: u64 = 60;
const SETTLES: Duration = Duration::from_secs(2);

fn systemctl(verb: &str, unit: &str) -> Result<(), String> {
    outside::run_within(PATIENCE, "systemctl", &["--user", verb, unit]).map(drop)
}

pub fn enable(unit: &str) -> Result<(), String> {
    systemctl("enable", unit)
}

pub fn disable(unit: &str) -> Result<(), String> {
    stop(unit)?;
    systemctl("disable", unit)
}

pub fn restart(unit: &str) -> Result<(), String> {
    systemctl("restart", unit)
}

pub fn stop(unit: &str) -> Result<(), String> {
    systemctl("stop", unit)
}

pub fn stays_up(unit: &str) -> Result<(), String> {
    thread::sleep(SETTLES);
    systemctl("is-active", unit).map_err(|_| {
        let words = "%s starts and stops again: journalctl --user -u %s says why";
        t(words, &[&unit, &unit])
    })
}

pub fn enabled(unit: &str) -> bool {
    let asked = outside::run_within(PATIENCE, "systemctl", &["--user", "is-enabled", unit]);
    asked.is_ok_and(|said| said.text().trim() == "enabled")
}
