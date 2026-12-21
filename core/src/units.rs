use crate::outside;

const PATIENCE: u64 = 60;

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

pub fn enabled(unit: &str) -> bool {
    let asked = outside::run_within(PATIENCE, "systemctl", &["--user", "is-enabled", unit]);
    asked.is_ok_and(|said| said.text().trim() == "enabled")
}
