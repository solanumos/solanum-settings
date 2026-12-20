use std::fs::OpenOptions;
use std::io::Write;

use solanum_common::words::t;

use crate::here::RFKILL;

const SWITCHES: &str = "/sys/class/rfkill";
const ALL: u8 = 0;
const BLUETOOTH: u8 = 2;
const CHANGE_ALL: u8 = 3;

pub fn blocked() -> Result<bool, String> {
    let mut found = false;
    let mut all = true;
    for entry in std::fs::read_dir(SWITCHES).into_iter().flatten().flatten() {
        let soft = std::fs::read_to_string(entry.path().join("soft")).unwrap_or_default();
        found = true;
        all &= soft.trim() == "1";
    }
    if found {
        Ok(all)
    } else {
        Err(t("This computer has no radios", &[]))
    }
}

pub fn block(on: bool) -> Result<(), String> {
    change(ALL, on)
}

pub fn unblock_bluetooth() -> Result<(), String> {
    change(BLUETOOTH, false)
}

fn change(kind: u8, on: bool) -> Result<(), String> {
    let event = [0, 0, 0, 0, kind, CHANGE_ALL, u8::from(on), 0];
    OpenOptions::new()
        .write(true)
        .open(RFKILL)
        .and_then(|mut device| device.write_all(&event))
        .map_err(|error| t("The radios couldn't be changed: %s", &[&error]))
}
