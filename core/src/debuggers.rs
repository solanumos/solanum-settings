use std::io;
use std::path::Path;

use solanum_common::fs;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;
use crate::values::{NO, YES};

pub const VERB: &str = "debug-any-program";
pub const ON: &str = "yes|no";
const SCOPE: &str = "/proc/sys/kernel/yama/ptrace_scope";
const FILE: &str = "/etc/sysctl.d/90-solanum-ptrace.conf";
const KEY: &str = "kernel.yama.ptrace_scope";
const PROGRAM: &str = "/usr/sbin/sysctl";
const MOST: u64 = 64;
const PATIENCE: u64 = 30;

pub fn here() -> bool {
    Path::new(SCOPE).exists()
}

fn scope() -> Result<String, String> {
    let scope = fs::read_text(Path::new(SCOPE), MOST)
        .map_err(|error| t("%s couldn't be read: %s", &[&SCOPE, &error]))?;
    Ok(scope.trim().to_string())
}

pub fn on() -> Result<String, String> {
    Ok(if scope()? == "0" { YES } else { NO }.to_string())
}

fn live(value: &str) -> Result<(), String> {
    let setting = format!("{KEY}={value}");
    let output = Limit::secs(PATIENCE)
        .capture(PROGRAM, &["-q", "-w", &setting])
        .map_err(|error| t("%s didn't run: %s", &[&"sysctl", &error]))?;
    if output.ok() {
        Ok(())
    } else {
        Err(outside::why("sysctl", &output))
    }
}

fn undone(error: io::Error, before: &str) -> String {
    let why = t("%s couldn't be changed: %s", &[&FILE, &error]);
    match live(before) {
        Ok(()) => why,
        Err(more) => format!("{why}; {more}"),
    }
}

pub fn allow(on: &str) -> Result<(), String> {
    let before = scope()?;
    if on == YES {
        live("0")?;
        let text = format!("{KEY} = 0\n");
        return fs::install(Path::new(FILE), text.as_bytes(), 0o644)
            .map_err(|error| undone(error, &before));
    }
    if before == "0" {
        live("1")?;
    }
    match std::fs::remove_file(FILE) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(undone(error, &before)),
        _ => Ok(()),
    }
}
