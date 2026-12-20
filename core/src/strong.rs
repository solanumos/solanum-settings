use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::words::t;

use crate::entries::{self, Entry, HEAD};
use crate::parts::read;

const PARTS: &str = "/sys/bus/pci/devices";
const GRAPHICS: &str = "0x03";
const MARK: &str = "X-Solanum-GPU";
const NVIDIA: &str = "/sys/module/nvidia";
const OFFLOAD: &str = "__NV_PRIME_RENDER_OFFLOAD=1 __GLX_VENDOR_LIBRARY_NAME=nvidia __VK_LAYER_NV_optimus=NVIDIA_only";
const PRIME: &str = "DRI_PRIME=1";
const END: &str = ".desktop";
const EXEC: &str = "Exec";
const ON_BUS: &str = "DBusActivatable";

pub fn here() -> bool {
    let parts = std::fs::read_dir(PARTS).into_iter().flatten().flatten();
    let kinds = parts.map(|part| read(&part.path().join("class")));
    kinds.filter(|kind| kind.starts_with(GRAPHICS)).count() > 1
}

fn own(id: &str) -> PathBuf {
    entries::yours().join(format!("{id}{END}"))
}

pub fn chosen() -> Vec<Entry> {
    let mut found = entries::listed(&[entries::yours()]);
    found.retain(|entry| entry.is(MARK));
    found
}

pub fn others() -> Vec<Entry> {
    let mut found = entries::listed(&entries::others());
    found.retain(|entry| entry.shown() && !own(&entry.id).exists());
    found
}

fn moved(entry: &Entry) -> String {
    let card = if Path::new(NVIDIA).exists() {
        OFFLOAD
    } else {
        PRIME
    };
    let changed = |key: &str, value: &str| match key {
        EXEC => Some(format!("{EXEC}=env {card} {}", value.trim_start())),
        ON_BUS => Some(format!("{ON_BUS}=false")),
        _ => None,
    };
    let line = |line: &str| {
        if line.trim() == HEAD {
            return format!("{HEAD}\n{MARK}=true");
        }
        let pair = line.split_once('=');
        let changed = pair.and_then(|(key, value)| changed(key.trim(), value));
        changed.unwrap_or_else(|| line.to_string())
    };
    let lines: Vec<String> = entry.text.lines().map(line).collect();
    lines.join("\n") + "\n"
}

pub fn add(id: &str) -> Result<(), String> {
    let app = others().into_iter().find(|app| app.id == id);
    let app = app.ok_or_else(|| t("There's no app %s here to add", &[&id]))?;
    let path = own(id);
    std::fs::create_dir_all(entries::yours())
        .and_then(|()| fs::write(&path, moved(&app).as_bytes()))
        .map_err(|error| t("%s couldn't be changed: %s", &[&path.display(), &error]))
}

pub fn remove(id: &str) -> Result<(), String> {
    if !chosen().iter().any(|entry| entry.id == id) {
        return Err(t("%s isn't on this list any more", &[&id]));
    }
    let path = own(id);
    std::fs::remove_file(&path)
        .map_err(|error| t("%s couldn't be changed: %s", &[&path.display(), &error]))
}
