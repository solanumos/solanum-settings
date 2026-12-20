use serde_json::Value;
use solanum_common::words::t;

use crate::{json, outside};

pub const PROGRAM: &str = "pactl";

#[derive(Clone, Copy)]
pub enum Way {
    Out,
    In,
}

#[derive(Clone, Debug, Default)]
pub struct Device {
    pub name: String,
    pub label: String,
    pub port: String,
    pub percent: u64,
    pub muted: bool,
    pub used: bool,
}

impl Way {
    fn pick<'a>(self, out: &'a str, into: &'a str) -> &'a str {
        match self {
            Way::Out => out,
            Way::In => into,
        }
    }

    fn word(self) -> &'static str {
        self.pick("sink", "source")
    }

    fn usual(self) -> &'static str {
        self.pick("@DEFAULT_SINK@", "@DEFAULT_SOURCE@")
    }

    pub fn devices(self) -> Result<Vec<Device>, String> {
        let info = printed(&["info"])?;
        let used = info[format!("default_{}_name", self.word())].as_str();
        let listed = printed(&["list", self.pick("sinks", "sources")])?;
        let all = listed.as_array().into_iter().flatten();
        let real = all.filter(|each| each["properties"]["device.class"] != "monitor");
        Ok(real.map(|each| device(each, used)).collect())
    }

    pub fn used(self) -> Result<Device, String> {
        let found = self.devices()?.into_iter().find(|device| device.used);
        found.ok_or_else(|| match self {
            Way::Out => t("There are no speakers", &[]),
            Way::In => t("There's no microphone", &[]),
        })
    }

    fn set(self, what: &str, device: &str, value: &str) -> Result<(), String> {
        let verb = format!("set-{}-{what}", self.word());
        outside::run(PROGRAM, &[&verb, device, value]).map(drop)
    }

    pub fn set_volume(self, percent: &str) -> Result<(), String> {
        self.set("volume", self.usual(), &format!("{percent}%"))
    }

    pub fn mute(self, on: bool) -> Result<(), String> {
        self.set("mute", self.usual(), if on { "1" } else { "0" })
    }

    pub fn choose(self, device: &str) -> Result<(), String> {
        let verb = format!("set-default-{}", self.word());
        outside::run(PROGRAM, &[&verb, device]).map(drop)
    }
}

fn printed(what: &[&str]) -> Result<Value, String> {
    let words = [PROGRAM, "--format=json"].iter().chain(what);
    let command: Vec<String> = words.map(|word| word.to_string()).collect();
    json::read(&command)
}

fn percent(device: &Value) -> u64 {
    let channels = device["volume"].as_object().into_iter().flatten();
    let loudest = channels.filter_map(|(_, channel)| {
        let text = channel["value_percent"].as_str()?;
        text.trim().trim_end_matches('%').parse().ok()
    });
    loudest.max().unwrap_or(0)
}

fn device(each: &Value, used: Option<&str>) -> Device {
    let word = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let (name, port) = (word(&each["name"]), word(&each["active_port"]));
    let ports = each["ports"].as_array().into_iter().flatten();
    let active = ports.into_iter().find(|each| each["name"] == port.as_str());
    let label = word(&each["description"]);
    Device {
        used: used == Some(name.as_str()),
        label: if label.is_empty() {
            name.clone()
        } else {
            label
        },
        port: active.map_or(String::new(), |port| word(&port["description"])),
        percent: percent(each),
        muted: each["mute"] == true,
        name,
    }
}
