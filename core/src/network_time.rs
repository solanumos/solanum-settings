use std::path::Path;

use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;
use crate::values::{NO, YES};

pub const VERB: &str = "network-time";
pub const ON: &str = "yes|no";
const PROGRAM: &str = "timedatectl";
const UNIT: &str = "/usr/lib/systemd/system/systemd-timesyncd.service";
const PATIENCE: u64 = 30;

pub fn here() -> bool {
    Path::new(UNIT).exists()
}

fn run(args: &[&str]) -> Result<String, String> {
    let output = Limit::secs(PATIENCE)
        .capture(PROGRAM, args)
        .map_err(|error| t("%s didn't run: %s", &[&PROGRAM, &error]))?;
    if output.ok() {
        Ok(output.text().trim().to_string())
    } else {
        Err(outside::why(PROGRAM, &output))
    }
}

pub fn on() -> Result<String, String> {
    let on = run(&["show", "--property=NTP", "--value"])? == YES;
    Ok(if on { YES } else { NO }.to_string())
}

pub fn turn(on: &str) -> Result<(), String> {
    let value = if on == YES { "true" } else { "false" };
    run(&["set-ntp", value]).map(|_| ())
}
