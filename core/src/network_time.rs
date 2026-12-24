use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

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
const ANSWERED: &str = "/run/systemd/timesync/synchronized";
const PATIENCE: u64 = 30;
const ANSWERS: Duration = Duration::from_secs(15);
const TICK: Duration = Duration::from_millis(200);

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

fn answered() -> Option<SystemTime> {
    std::fs::metadata(ANSWERED).ok()?.modified().ok()
}

pub fn sync() -> Result<(), String> {
    if on()? != YES {
        let words = "The clock isn't set from the internet: turn on automatic date and time first";
        return Err(t(words, &[]));
    }
    let before = answered();
    asked("systemctl", &["restart", SERVICE])?;
    let end = Instant::now() + ANSWERS;
    while Instant::now() < end {
        if answered().is_some_and(|now| Some(now) != before) {
            return Ok(());
        }
        thread::sleep(TICK);
    }
    let words =
        "No time server answered, so the clock is as it was. Check the network, then try again";
    Err(t(words, &[]))
}
