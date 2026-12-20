use std::os::unix::fs::MetadataExt;
use std::thread;
use std::time::{Duration, Instant};

use solanum_common::run::{self, Limit};
use solanum_common::words::t;

const SHORTEST: usize = 15;
const PATIENCE: Duration = Duration::from_secs(3);
const STEADY: Duration = Duration::from_millis(300);

fn uid() -> Option<u32> {
    std::fs::metadata("/proc/self").ok().map(|info| info.uid())
}

fn short(name: &str) -> &str {
    name.char_indices()
        .nth(SHORTEST)
        .map_or(name, |(at, _)| &name[..at])
}

fn alive(stat: &str, name: &str) -> bool {
    let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else {
        return false;
    };
    let state = stat[close + 1..].trim_start().chars().next();
    open < close && &stat[open + 1..close] == short(name) && !matches!(state, Some('Z' | 'X'))
}

pub fn running(name: &str) -> bool {
    let Some(mine) = uid() else {
        return false;
    };
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.metadata().is_ok_and(|info| info.uid() == mine))
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|pid| pid.bytes().all(|byte| byte.is_ascii_digit()))
        })
        .any(|entry| {
            std::fs::read_to_string(entry.path().join("stat")).is_ok_and(|stat| alive(&stat, name))
        })
}

pub fn wait(name: &str, on: bool) -> Result<(), String> {
    let until = Instant::now() + PATIENCE;
    while running(name) != on && Instant::now() < until {
        thread::sleep(Duration::from_millis(50));
    }
    if on {
        thread::sleep(STEADY);
    }
    match (running(name), on) {
        (true, false) => Err(t("%s didn't stop", &[&name])),
        (false, true) => Err(t("%s stopped as soon as it started", &[&name])),
        _ => Ok(()),
    }
}

pub fn stop(name: &str) -> Result<(), String> {
    if !running(name) {
        return Ok(());
    }
    let mine = uid().unwrap_or_default().to_string();
    Limit::secs(5)
        .capture("pkill", &["-x", "-u", &mine, short(name)])
        .map_err(|error| t("%s couldn't be stopped: %s", &[&name, &error]))?;
    wait(name, false)
}

pub fn set(name: &str, start: &[String], on: bool) -> Result<(), String> {
    if !on {
        return stop(name);
    }
    if running(name) {
        return Ok(());
    }
    run::detach(&start[0], &start[1..])
        .map_err(|error| t("%s didn't start: %s", &[&name, &error]))?;
    wait(name, true)
}
