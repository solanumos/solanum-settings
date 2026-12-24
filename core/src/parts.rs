use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::run::Limit;
use solanum_common::words::t;

const GRAPHICS: [&str; 3] = [
    "VGA compatible controller",
    "3D controller",
    "Display controller",
];
const DRIVEN: [&str; 9] = [
    "Network controller",
    "Ethernet controller",
    "Audio device",
    "Multimedia audio controller",
    "USB controller",
    "SATA controller",
    "Non-Volatile memory controller",
    "SD Host controller",
    "RAID bus controller",
];
const ENDS: [&str; 7] = [
    " Corporation",
    " Corp",
    ", ",
    " Co.",
    " Co ",
    " Inc",
    " Ltd",
];
const CAMERAS: &str = "/sys/class/video4linux";
const DASHES: [char; 5] = [' ', '│', '├', '└', '─'];
const PATIENCE: u64 = 10;
const MOST: u64 = 64 * 1024;

#[derive(Clone, Debug, Default)]
pub struct Part {
    pub slot: String,
    pub kind: String,
    pub maker: String,
    pub model: String,
    pub driver: String,
}

#[derive(Clone, Debug)]
pub struct Camera {
    pub node: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub low: i64,
    pub high: i64,
    pub step: i64,
    pub now: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Dock {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub kind: String,
    pub status: String,
    pub stored: String,
}

fn said(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Limit::secs(PATIENCE)
        .env("LC_ALL", "C")
        .capture(program, args);
    let output = output.map_err(|error| t("%s didn't run: %s", &[&program, &error]))?;
    Ok(output.text())
}

pub fn read(path: &Path) -> String {
    let text = fs::read_text(path, MOST).unwrap_or_default();
    text.trim().to_string()
}

fn bracketed(text: &str) -> Option<&str> {
    let (_, rest) = text.split_once('[')?;
    Some(rest.split_once(']')?.0)
}

pub fn named(maker: &str, model: &str) -> String {
    let short = bracketed(maker).and_then(|maker| maker.split('/').next());
    let end = ENDS.iter().filter_map(|end| maker.find(end)).min();
    let maker = short.unwrap_or(&maker[..end.unwrap_or(maker.len())]);
    format!("{maker} {model}").trim().to_string()
}

impl Part {
    fn read(block: &str) -> Part {
        let field = |key: &str| {
            let mut lines = block.lines().filter_map(|line| line.split_once(":\t"));
            let found = lines.find(|(name, _)| *name == key);
            found.map_or(String::new(), |(_, value)| value.trim().to_string())
        };
        Part {
            slot: field("Slot"),
            kind: field("Class"),
            maker: field("Vendor"),
            model: field("Device"),
            driver: field("Driver"),
        }
    }

    pub fn name(&self) -> String {
        named(&self.maker, bracketed(&self.model).unwrap_or(&self.model))
    }

    pub fn graphics(&self) -> bool {
        GRAPHICS.contains(&self.kind.as_str())
    }

    pub fn undriven(&self) -> bool {
        self.driver.is_empty() && DRIVEN.contains(&self.kind.as_str())
    }
}

pub fn parts() -> Result<Vec<Part>, String> {
    let text = said("lspci", &["-vmmk"])?;
    let parts: Vec<Part> = text.split("\n\n").map(Part::read).collect();
    Ok(parts
        .into_iter()
        .filter(|part| !part.kind.is_empty())
        .collect())
}

pub fn cameras() -> Vec<Camera> {
    let entries = std::fs::read_dir(CAMERAS).into_iter().flatten().flatten();
    let mut folders: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
    folders.sort();
    let camera = |folder: PathBuf| {
        let node = folder.file_name()?.to_string_lossy().into_owned();
        let name = read(&folder.join("name"));
        let first = read(&folder.join("index")) == "0";
        (first && !name.is_empty() && node.starts_with("video")).then_some(Camera { node, name })
    };
    folders.into_iter().filter_map(camera).collect()
}

impl Light {
    fn read(line: &str) -> Option<Light> {
        line.trim_start().strip_prefix("brightness ")?;
        let field = |key: &str| {
            let mut words = line.split_whitespace();
            words.find_map(|word| word.strip_prefix(key)?.strip_prefix('=')?.parse().ok())
        };
        let (low, high): (i64, i64) = (field("min")?, field("max")?);
        (high > low).then_some(Light {
            step: field("step").unwrap_or(1).max(1),
            now: field("value")?,
            low,
            high,
        })
    }

    pub fn percent(&self) -> i64 {
        let tenths = (self.now - self.low) * 10;
        let span = self.high - self.low;
        (tenths + span / 2).div_euclid(span).clamp(0, 10) * 10
    }

    pub fn at(&self, percent: i64) -> i64 {
        let steps = (self.high - self.low) * percent / 100 / self.step;
        self.low + steps * self.step
    }
}

pub fn light(node: &str) -> Option<Light> {
    let text = said("v4l2-ctl", &["-d", &format!("/dev/{node}"), "--list-ctrls"]);
    text.ok()?.lines().find_map(Light::read)
}

pub fn docks() -> Result<Vec<Dock>, String> {
    let mut found: Vec<Dock> = Vec::new();
    for line in said("boltctl", &["list"])?.lines() {
        let line = line.trim_start_matches(DASHES).trim_end();
        let Some((key, value)) = line.split_once(':') else {
            found.extend((!line.is_empty()).then(Dock::default));
            continue;
        };
        let Some(dock) = found.last_mut() else {
            continue;
        };
        let kept = match key {
            "uuid" => &mut dock.id,
            "name" => &mut dock.name,
            "vendor" => &mut dock.maker,
            "type" => &mut dock.kind,
            "status" => &mut dock.status,
            "stored" => &mut dock.stored,
            _ => continue,
        };
        *kept = value.trim().to_string();
    }
    found.retain(|dock| dock.kind != "host" && !dock.id.is_empty() && !dock.name.is_empty());
    Ok(found)
}
