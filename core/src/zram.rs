use std::io;
use std::path::Path;

use solanum_common::fs;
use solanum_common::words::t;

use crate::disks;
use crate::swap;
use crate::values::NO;

const GENERATOR: &str = "/usr/lib/systemd/system-generators/zram-generator";
const FILE: &str = "/etc/systemd/zram-generator.conf.d/50-solanum.conf";
const KERNEL: &str = "/etc/sysctl.d/90-solanum-swap.conf";
const EAGER: &str = "vm.swappiness = 180\nvm.page-cluster = 0\n";
const CALM: [&str; 2] = ["vm.swappiness=60", "vm.page-cluster=3"];
const UNIT: &str = "dev-zram0.swap";
const DEVICE: &str = "/dev/zram0";
const SIZE: &str = "zram-size";
pub const USUAL: &str = "usual";
const PERCENTS: [&str; 3] = ["25", "50", "100"];
const MOST: u64 = 64 * 1024;

pub fn here() -> bool {
    Path::new(GENERATOR).exists()
}

pub fn text(size: &str) -> Option<String> {
    match size {
        USUAL => None,
        NO => Some(format!("[zram0]\n{SIZE} = 0\n")),
        percent => Some(format!(
            "[zram0]\n{SIZE} = ram * {percent} / 100\ncompression-algorithm = zstd\nswap-priority = 100\n"
        )),
    }
}

pub fn size(text: Option<&str>) -> String {
    let Some(text) = text else {
        return USUAL.to_string();
    };
    let lines = text.lines().filter_map(|line| line.split_once('='));
    let value = lines.filter(|(key, _)| key.trim() == SIZE).last();
    match value.map(|(_, value)| value.trim()) {
        None => USUAL.to_string(),
        Some("0") => NO.to_string(),
        Some(value) => {
            let percent = value.strip_prefix("ram * ");
            let percent = percent.and_then(|value| value.strip_suffix(" / 100"));
            percent.unwrap_or(value).to_string()
        }
    }
}

fn kept() -> Result<Option<String>, String> {
    match fs::read_text(Path::new(FILE), MOST) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(t("%s couldn't be read: %s", &[&FILE, &error])),
    }
}

pub fn now() -> Result<String, String> {
    Ok(size(kept()?.as_deref()))
}

fn write(path: &str, text: Option<&str>) -> Result<(), String> {
    let path = Path::new(path);
    let done = match text {
        Some(text) => path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| fs::install(path, text.as_bytes(), 0o644)),
        None => match std::fs::remove_file(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            done => done,
        },
    };
    done.map_err(|error| t("%s couldn't be changed: %s", &[&path.display(), &error]))
}

fn start(text: Option<&str>, on: bool) -> Result<(), String> {
    write(FILE, text)?;
    swap::run("systemctl", &["daemon-reload"])?;
    match on {
        true => swap::run("systemctl", &["start", UNIT]),
        false => Ok(()),
    }
}

fn kernel(on: bool) -> Result<(), String> {
    if !on && !Path::new(KERNEL).exists() {
        return Ok(());
    }
    if !on {
        write(KERNEL, None)?;
        return swap::run("sysctl", &["-q", "-w", CALM[0], CALM[1]]);
    }
    write(KERNEL, Some(EAGER))?;
    swap::run("sysctl", &["-q", "-p", KERNEL])
}

pub fn change(size: &str) -> Result<(), String> {
    if !here() {
        return Err(t("systemd-zram-generator isn't installed", &[]));
    }
    if ![NO, USUAL].contains(&size) && !PERCENTS.contains(&size) {
        return Err(t("%s isn't a size for zram", &[&size]));
    }
    let before = kept()?;
    let swaps = disks::swaps();
    let was = swaps.iter().any(|swap| swap.name == DEVICE);
    if was {
        swap::fits_in_memory(DEVICE, &swaps, swap::free_memory())?;
        swap::run("systemctl", &["stop", UNIT])?;
    }
    let on = size != NO;
    if let Err(why) = start(text(size).as_deref(), on) {
        return Err(match start(before.as_deref(), was) {
            Ok(()) => why,
            Err(more) => format!("{why}; {more}"),
        });
    }
    kernel(on).map_err(|why| {
        let words = "zram is as you chose, but the kernel didn't take its own settings for it: %s";
        t(words, &[&why])
    })
}

pub fn sizes() -> Vec<(String, String)> {
    let words = [
        (NO, "Off"),
        (USUAL, "Half of your memory, 4 GB at most"),
        ("25", "A quarter of your memory"),
        ("50", "Half of your memory"),
        ("100", "As much as your memory"),
    ];
    let pair = |(value, label): (&str, &str)| (value.to_string(), t(label, &[]));
    words.into_iter().map(pair).collect()
}
