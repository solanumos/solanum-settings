use std::path::Path;

use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::firewall;
use crate::outside;
use crate::values::{NO, YES};

pub const PRINTERS: &str = "printer-sharing";
pub const SSH: &str = "ssh-policy";
pub const ON: &str = "yes|no";
const PROGRAM: &str = "/usr/sbin/cupsctl";
const SYSTEMCTL: &str = "/usr/bin/systemctl";
const SERVER: &str = "ssh.service";
const SOCKET: &str = "ssh.socket";
const UNIT: &str = "/usr/lib/systemd/system/ssh.service";
const SOCKET_UNIT: &str = "/usr/lib/systemd/system/ssh.socket";
const SHARED: &str = "_share_printers=1";
const PORTS: &str = "631/tcp 5353/udp";
const TRUSTED: &str = "printing";
const PATIENCE: u64 = 30;

pub fn here() -> bool {
    Path::new(PROGRAM).exists()
}

fn cupsctl(args: &[&str]) -> Result<String, String> {
    let output = Limit::secs(PATIENCE)
        .capture(PROGRAM, args)
        .map_err(|error| t("%s didn't run: %s", &[&"cupsctl", &error]))?;
    if output.ok() {
        Ok(output.text())
    } else {
        Err(outside::why("cupsctl", &output))
    }
}

pub fn printers() -> Result<String, String> {
    let said = cupsctl(&[])?;
    let shared = said.lines().any(|line| line.trim() == SHARED);
    Ok(if shared { YES } else { NO }.to_string())
}

fn also(why: String, undone: Result<(), String>) -> String {
    match undone {
        Ok(()) => why,
        Err(more) => format!("{why}; {more}"),
    }
}

pub fn share_printers(on: &str) -> Result<(), String> {
    if on != YES {
        cupsctl(&["--no-share-printers"])?;
        return firewall::trust(TRUSTED, "");
    }
    firewall::trust(TRUSTED, PORTS).map_err(|why| also(why, firewall::forget(TRUSTED)))?;
    let shared = cupsctl(&["--share-printers"]);
    shared
        .map(|_| ())
        .map_err(|why| also(why, firewall::trust(TRUSTED, "")))
}

pub fn ssh_here() -> bool {
    Path::new(UNIT).exists()
}

fn systemctl(args: &[&str]) -> Result<String, String> {
    let output = Limit::secs(PATIENCE)
        .capture(SYSTEMCTL, args)
        .map_err(|error| t("%s didn't run: %s", &[&"systemctl", &error]))?;
    let said = output.text().trim().to_string();
    match output.ok() || (args[0] == "is-enabled" && !said.is_empty()) {
        true => Ok(said),
        false => Err(outside::why("systemctl", &output)),
    }
}

fn with_units(first: &[&'static str]) -> Vec<&'static str> {
    let mut args = first.to_vec();
    if Path::new(SOCKET_UNIT).exists() {
        args.push(SOCKET);
    }
    args.push(SERVER);
    args
}

pub fn ssh() -> Result<String, String> {
    let said = systemctl(&with_units(&["is-enabled"]))?;
    let on = said.lines().any(|state| state.trim() == "enabled");
    Ok(if on { YES } else { NO }.to_string())
}

pub fn serve_ssh(on: &str) -> Result<(), String> {
    if on != YES {
        return systemctl(&with_units(&["disable", "--now"])).map(|_| ());
    }
    let before = systemctl(&["is-enabled", SERVER])?;
    let started = systemctl(&["enable", "--now", SERVER]).map(|_| ());
    started.map_err(|why| match before.as_str() {
        "enabled" => why,
        _ => also(why, systemctl(&["disable", SERVER]).map(|_| ())),
    })
}
