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
const PROGRAM: &str = "/usr/sbin/sysctl";
const MOST: u64 = 64;
const PATIENCE: u64 = 30;

pub fn here() -> bool {
    Path::new(SCOPE).exists()
}

pub fn on() -> Result<String, String> {
    let scope = fs::read_text(Path::new(SCOPE), MOST)
        .map_err(|error| t("%s couldn't be read: %s", &[&SCOPE, &error]))?;
    Ok(if scope.trim() == "0" { YES } else { NO }.to_string())
}

pub fn allow(on: &str) -> Result<(), String> {
    let scope = if on == YES { "0" } else { "1" };
    let text = format!("kernel.yama.ptrace_scope = {scope}\n");
    fs::install(Path::new(FILE), text.as_bytes(), 0o644)
        .map_err(|error| t("%s couldn't be changed: %s", &[&FILE, &error]))?;
    let output = Limit::secs(PATIENCE)
        .capture(PROGRAM, &["-q", "-p", FILE])
        .map_err(|error| t("%s didn't run: %s", &[&"sysctl", &error]))?;
    if output.ok() {
        Ok(())
    } else {
        Err(outside::why("sysctl", &output))
    }
}
