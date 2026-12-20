use std::io;
use std::path::{Path, PathBuf};

use solanum_common::words::t;
use solanum_common::{fs, log};

use crate::entries::{self, Entry};
use crate::{data, outside};

const SHIPPED: &str = "/etc/xdg/autostart";
const END: &str = ".desktop";
const HIDDEN: &str = "Hidden";
const SKIPPED: &str = "X-systemd-skip";
const GNOME: &str = "X-GNOME-Autostart-enabled";
const OURS: [&str; 8] = [
    "nm-applet",
    "blueman",
    "lxpolkit",
    "orca-autostart",
    "xdg-user-dirs",
    "user-dirs-update-gtk",
    "at-spi-dbus-bus",
    "geoclue-demo-agent",
];

pub struct Start {
    pub entry: Entry,
    pub yours: bool,
    pub on: bool,
}

fn folder() -> PathBuf {
    data::config().join("autostart")
}

fn part(entry: &Entry) -> bool {
    OURS.contains(&entry.id.as_str())
        || entry.id.starts_with("gnome-keyring-")
        || entry.id.contains("polkit")
        || entry.id.starts_with("solanum-")
}

pub fn all() -> Vec<Start> {
    let shipped = entries::listed(&[PathBuf::from(SHIPPED)]);
    let own = entries::listed(&[folder()]);
    let theirs = |id: &str| shipped.iter().any(|entry| entry.id == id);
    let left = shipped
        .iter()
        .filter(|entry| !own.iter().any(|each| each.id == entry.id));
    let start = |entry: &Entry| Start {
        yours: !theirs(&entry.id),
        on: !entry.is(HIDDEN),
        entry: entry.clone(),
    };
    let known = |id: &str| shipped.iter().find(|entry| entry.id == id);
    let own = own.iter().map(|entry| {
        let bare = entry.value("Exec").is_empty();
        let whole = known(&entry.id).filter(|_| bare).unwrap_or(entry);
        Start {
            entry: whole.clone(),
            ..start(entry)
        }
    });
    let mut all: Vec<Start> = own.chain(left.map(start)).collect();
    all.retain(|start| {
        let entry = &start.entry;
        let off =
            !start.on && !start.yours && !folder().join(format!("{}{END}", entry.id)).exists();
        entry.runs() && entry.fits() && !entry.is(SKIPPED) && !part(entry) && !off
    });
    all
}

pub fn others() -> Vec<Entry> {
    let there = all();
    let mut apps = entries::installed();
    apps.retain(|app| {
        app.shown() && !part(app) && !there.iter().any(|start| start.entry.id == app.id)
    });
    apps
}

fn failed(path: &Path, error: &io::Error) -> String {
    t("%s couldn't be changed: %s", &[&path.display(), error])
}

fn read_again() {
    if let Err(why) = outside::run("systemctl", &["--user", "daemon-reload"]) {
        log::warn(why);
    }
}

fn keep(entry: &Entry, on: bool) -> Result<(), String> {
    let path = folder().join(format!("{}{END}", entry.id));
    let off = if on { "false" } else { "true" };
    let mut changes = vec![(HIDDEN, off)];
    if !entry.value(GNOME).is_empty() {
        changes.push((GNOME, if on { "true" } else { "false" }));
    }
    std::fs::create_dir_all(folder())
        .and_then(|()| fs::write(&path, entry.with(&changes).as_bytes()))
        .map_err(|error| failed(&path, &error))?;
    read_again();
    Ok(())
}

fn known(id: &str) -> Result<Start, String> {
    let start = all().into_iter().find(|start| start.entry.id == id);
    start.ok_or_else(|| t("%s doesn't start with the desktop", &[&id]))
}

pub fn turn(id: &str, on: bool) -> Result<(), String> {
    keep(&known(id)?.entry, on)
}

pub fn add(id: &str) -> Result<(), String> {
    let app = others().into_iter().find(|app| app.id == id);
    let app = app.ok_or_else(|| t("There's no app %s here to add", &[&id]))?;
    keep(&app, true)
}

pub fn remove(id: &str) -> Result<(), String> {
    if !known(id)?.yours {
        return Err(t("%s came with a package: turn it off instead", &[&id]));
    }
    let path = folder().join(format!("{id}{END}"));
    fs::trash(&path).map_err(|error| failed(&path, &error))?;
    read_again();
    Ok(())
}
