use crate::outside;

const PATIENCE: u64 = 60;

fn systemctl(verb: &str, unit: &str) -> Result<(), String> {
    outside::run_within(PATIENCE, "systemctl", &["--user", verb, unit]).map(drop)
}

pub fn restart(unit: &str) -> Result<(), String> {
    systemctl("restart", unit)
}

pub fn stop(unit: &str) -> Result<(), String> {
    systemctl("stop", unit)
}
