use std::path::Path;

use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;
use crate::values::{NO, YES};

pub const VERB: &str = "network-time";
pub const SYNC: &str = "sync-clock";
pub const ON: &str = "yes|no";
const PROGRAM: &str = "timedatectl";
const UNIT: &str = "/usr/lib/systemd/system/systemd-timesyncd.service";
const SERVICE: &str = "systemd-timesyncd.service";
const PATIENCE: u64 = 30;

pub fn here() -> bool {
    Path::new(UNIT).exists()
}

fn asked(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Limit::secs(PATIENCE)
        .capture(program, args)
        .map_err(|error| t("%s didn't run: %s", &[&program, &error]))?;
    if output.ok() {
        Ok(output.text().trim().to_string())
    } else {
        Err(outside::why(program, &output))
    }
}

fn run(args: &[&str]) -> Result<String, String> {
    asked(PROGRAM, args)
}

pub fn on() -> Result<String, String> {
    let on = run(&["show", "--property=NTP", "--value"])? == YES;
    Ok(if on { YES } else { NO }.to_string())
}

pub fn turn(on: &str) -> Result<(), String> {
    let value = if on == YES { "true" } else { "false" };
    run(&["set-ntp", value]).map(|_| ())
}

pub fn sync() -> Result<(), String> {
    if on()? != YES {
        let words = "The clock isn't set from the internet: turn on automatic date and time first";
        return Err(t(words, &[]));
    }
    asked("systemctl", &["restart", SERVICE]).map(|_| ())
}
