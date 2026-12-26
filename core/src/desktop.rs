use std::ffi::OsStr;
use std::sync::atomic::{AtomicBool, Ordering};

use solanum_common::run;
use solanum_common::words::t;

use crate::row::{Keep, Kind, Row};

const SIGNS: [&str; 3] = ["WAYLAND_DISPLAY", "SWAYSOCK", "DISPLAY"];
const PLAIN: [&str; 1] = ["systemctl"];
const OWN: [&str; 7] = [
    "printers.older",
    "accounts.switch",
    "sharing.folders-add",
    "sharing.media-add",
    "sharing.cast-add",
    "sharing.receive-add",
    "sharing.tailscale-add",
];

static WITHOUT: AtomicBool = AtomicBool::new(false);

pub fn here() -> bool {
    let set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    SIGNS.into_iter().any(set)
}

pub fn go_without() {
    WITHOUT.store(true, Ordering::SeqCst);
}

pub fn without() -> bool {
    WITHOUT.load(Ordering::SeqCst)
}

pub fn words() -> String {
    t("It needs the desktop", &[])
}

pub(crate) fn unreached(error: &dyn std::fmt::Display) -> String {
    match without() {
        true => words(),
        false => t("Sway can't be reached: %s", &[error]),
    }
}

pub(crate) fn start<S: AsRef<OsStr>>(program: &str, args: &[S]) -> Result<(), String> {
    if without() {
        return Err(words());
    }
    run::detach(program, args).map_err(|error| t("%s didn't start: %s", &[&program, &error]))
}

impl Row {
    pub fn needs_desktop(&self) -> bool {
        match self.keep() {
            Keep::Run(command) => {
                let program = command.first().map_or("", String::as_str);
                self.kind == Kind::Button && !self.events && !PLAIN.contains(&program)
            }
            Keep::Program { .. } => true,
            _ => OWN.contains(&self.name.as_str()),
        }
    }
}
