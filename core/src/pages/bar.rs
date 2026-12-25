use std::io;
use std::path::PathBuf;

use serde_json::{Map, Value, json};
use solanum_common::config::Conf;
use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::arrange::placed;
use crate::own::Own;
use crate::{apps, live, outside};

const MOST: u64 = 1 << 20;
const FILE: &str = "bar/config.jsonc";
const CLOCK: &str = "bar/options/clock.jsonc";
const SIDE: &str = "bar/side/clock.jsonc";
const LAYOUTS: [&str; 3] = ["full", "minimal", "vertical"];
const SWITCHED: [(&str, &str); 2] = [
    ("custom/search", "search"),
    ("custom/accessibility", "accessibility"),
];
const LINES: [&str; 3] = ["modules-left", "modules-center", "modules-right"];
const DESKTOP: &str = "org.gnome.desktop.interface";
const HOURS: &str = "clock-format";
const WHOLE: &str = "24h";
const HALF: &str = "12h";
const DOCK: &str = "exec systemctl --user restart solanum-dock.service";
const CLOCKS: [(&str, &str, u64); 4] = [
    ("full", "{:%a %d %b  %H:%M}", 60),
    ("date", "{:%d %b  %H:%M}", 60),
    ("time", "{:%H:%M}", 60),
    ("seconds", "{:%H:%M:%S}", 1),
];
const NAMES: [(&str, &str); 31] = [
    ("custom/search", "Search"),
    ("sway/workspaces", "Workspaces"),
    ("sway/mode", "Key mode"),
    ("sway/scratchpad", "Hidden windows"),
    ("sway/window", "Window title"),
    ("wlr/taskbar", "Open windows"),
    ("mpris", "Playing now"),
    ("clock", "Clock"),
    ("custom/focus", "Focus timer"),
    ("custom/weather", "Weather"),
    ("custom/recording", "Recording"),
    ("privacy", "Camera and microphone"),
    ("custom/awake", "Stay awake"),
    ("idle_inhibitor", "Stay awake button"),
    ("tray", "Tray"),
    ("group/load", "Processor and memory"),
    ("cpu", "Processor"),
    ("memory", "Memory"),
    ("temperature", "Temperature"),
    ("network", "Network"),
    ("custom/vpn", "VPN"),
    ("bluetooth", "Bluetooth"),
    ("custom/phone", "Phone"),
    ("pulseaudio", "Volume"),
    ("backlight", "Brightness"),
    ("power-profiles-daemon", "Power mode"),
    ("battery", "Battery"),
    ("custom/power", "Power"),
    ("sway/language", "Keyboard layout"),
    ("custom/accessibility", "Accessibility"),
    ("custom/notifications", "Notifications"),
];

pub const ROWS: &[Own] = &[
    Own {
        name: "bar.layout",
        here: installed,
        get: layout,
        set: set_layout,
        choices: None,
    },
    Own {
        name: "bar.widgets",
        here: installed,
        get: widgets,
        set: set_widgets,
        choices: Some(names),
    },
    Own {
        name: "bar.clock",
        here: installed,
        get: clock,
        set: set_clock,
        choices: None,
    },
    Own {
        name: "time.hours",
        here: installed,
        get: hours,
        set: set_hours,
        choices: None,
    },
    Own {
        name: "bar.pins",
        here: docked,
        get: pins,
        set: set_pins,
        choices: Some(pinnable),
    },
];

struct Config {
    layout: &'static str,
    own: Option<Value>,
}

fn preset(layout: &str) -> PathBuf {
    paths::package("bar").join(format!("{layout}.jsonc"))
}

fn installed() -> bool {
    preset(LAYOUTS[0]).is_file()
}

fn docked() -> bool {
    paths::package("desktop").join("dock.conf").is_file()
}

fn yours(file: &str) -> String {
    let path = paths::yours(file);
    t(
        "%s is your own file, so Settings leaves it as it is",
        &[&path.display()],
    )
}

fn read(path: &std::path::Path) -> Option<Value> {
    serde_json::from_str(&fs::read_text(path, MOST).ok()?).ok()
}

fn ours(value: &Value) -> Option<&'static str> {
    let object = value.as_object()?;
    let known = |key: &String| key == "include" || LINES.contains(&key.as_str());
    let [include] = object.get("include")?.as_array()?.as_slice() else {
        return None;
    };
    let layout = LAYOUTS
        .into_iter()
        .find(|layout| preset(layout).to_str() == include.as_str())?;
    (object.len() == 1 + LINES.len() && object.keys().all(known)).then_some(layout)
}

fn config() -> Result<Config, String> {
    let path = paths::yours(FILE);
    let plain = |layout| Config { layout, own: None };
    match std::fs::read_link(&path) {
        Ok(target) => LAYOUTS
            .into_iter()
            .find(|layout| preset(layout) == target)
            .map(plain)
            .ok_or_else(|| yours(FILE)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(plain(LAYOUTS[0])),
        Err(_) => {
            let own = read(&path);
            let layout = own.as_ref().and_then(ours).ok_or_else(|| yours(FILE))?;
            Ok(Config { layout, own })
        }
    }
}

fn failed(path: &std::path::Path, error: io::Error) -> String {
    t("%s couldn't be changed: %s", &[&path.display(), &error])
}

fn write(file: &str, value: &Value) -> Result<(), String> {
    let path = paths::yours(file);
    let mut text = format!("{value:#}");
    text.push('\n');
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    folder
        .and_then(|()| fs::write(&path, text.as_bytes()))
        .map_err(|error| failed(&path, error))
}

fn remove(file: &str) -> Result<(), String> {
    let path = paths::yours(file);
    match std::fs::remove_file(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failed(&path, error)),
        _ => Ok(()),
    }
}

fn link(target: &std::path::Path, file: &str) -> Result<(), String> {
    let path = paths::yours(file);
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    folder
        .and_then(|()| fs::link(target, &path))
        .map_err(|error| failed(&path, error))
}

fn layout() -> Result<String, String> {
    config().map(|config| config.layout.to_string())
}

fn set_layout(layout: &str) -> Result<(), String> {
    config()?;
    if layout == LAYOUTS[0] {
        return remove(FILE);
    }
    link(&preset(layout), FILE)
}

fn arranged(value: &Value) -> String {
    let line = |key: &&str| -> String {
        let names = value[*key].as_array().into_iter().flatten();
        let names: Vec<&str> = names.filter_map(Value::as_str).collect();
        names.join(" ")
    };
    LINES.iter().map(line).collect::<Vec<_>>().join("|")
}

fn shipped(layout: &str) -> Result<Value, String> {
    let path = preset(layout);
    read(&path).ok_or_else(|| t("%s can't be read", &[&path.display()]))
}

fn widgets() -> Result<String, String> {
    whole().map(|value| seen(&value))
}

fn whole() -> Result<String, String> {
    let config = config()?;
    let shown = match config.own {
        Some(own) => own,
        None => shipped(config.layout)?,
    };
    Ok(arranged(&shown))
}

fn switched(name: &str) -> Option<String> {
    let (_, option) = SWITCHED.iter().find(|(widget, _)| *widget == name)?;
    Some(format!("bar/options/{option}.jsonc"))
}

fn off(name: &str) -> bool {
    switched(name).is_some_and(|option| !paths::yours(&option).exists())
}

fn seen(value: &str) -> String {
    let line = |line: &str| -> String {
        let names = line.split_whitespace().filter(|name| !off(name));
        names.collect::<Vec<_>>().join(" ")
    };
    value.split('|').map(line).collect::<Vec<_>>().join("|")
}

fn turn(value: &str) -> Result<(), String> {
    for (name, option) in SWITCHED {
        let on = value.split(['|', ' ']).any(|each| each == name);
        let file = format!("bar/options/{option}.jsonc");
        let target = paths::package("bar")
            .join("options")
            .join(format!("{option}.jsonc"));
        match on {
            true if off(name) && target.is_file() => link(&target, &file)?,
            false if paths::yours(&file).is_symlink() => remove(&file)?,
            _ => {}
        }
    }
    Ok(())
}

fn set_widgets(value: &str) -> Result<(), String> {
    turn(value)?;
    let layout = config()?.layout;
    let hidden: Vec<&str> = SWITCHED
        .map(|(name, _)| name)
        .into_iter()
        .filter(|name| off(name))
        .collect();
    let value = placed(&whole()?, value, &hidden);
    let value = value.as_str();
    if arranged(&shipped(layout)?) == value {
        return set_layout(layout);
    }
    let mut own = Map::new();
    own.insert("include".to_string(), json!([preset(layout)]));
    for (key, line) in LINES.iter().zip(value.split('|')) {
        let names: Vec<&str> = line.split_whitespace().collect();
        own.insert(key.to_string(), json!(names));
    }
    let path = paths::yours(FILE);
    if path.is_symlink() {
        remove(FILE)?;
    }
    write(FILE, &Value::Object(own))
}

fn names() -> Vec<(String, String)> {
    let modules = read(&paths::package("bar").join("modules.jsonc")).unwrap_or_default();
    let modules = modules.as_object().cloned().unwrap_or_default();
    let grouped = modules
        .values()
        .filter_map(|value| value["modules"].as_array());
    let grouped: Vec<&str> = grouped.flatten().filter_map(Value::as_str).collect();
    let mut found: Vec<String> = modules
        .iter()
        .filter(|(name, value)| value.is_object() && !grouped.contains(&name.as_str()))
        .map(|(name, _)| name.clone())
        .collect();
    let shown = LAYOUTS.iter().filter_map(|layout| shipped(layout).ok());
    let shown: Vec<String> = shown
        .map(|value| arranged(&value))
        .chain(widgets())
        .collect();
    for name in shown.iter().flat_map(|value| value.split(['|', ' '])) {
        if !name.is_empty() && !found.iter().any(|known| known == name) {
            found.push(name.to_string());
        }
    }
    let label = |name: &str| NAMES.iter().find(|(known, _)| *known == name);
    let mut named: Vec<(String, String)> = found
        .into_iter()
        .map(|name| {
            let label = label(&name).map(|(_, label)| t(label, &[]));
            let label = label.unwrap_or_else(|| name.clone());
            (name, label)
        })
        .collect();
    named.sort_by_key(|(_, label)| label.to_lowercase());
    named
}

fn twelve(format: &str) -> String {
    format
        .replace("%H:%M:%S", "%I:%M:%S %p")
        .replace("%H:%M", "%I:%M %p")
}

fn shown_clock() -> Result<(&'static str, bool), String> {
    let path = paths::yours(CLOCK);
    if !path.exists() {
        return Ok((CLOCKS[0].0, false));
    }
    let own = read(&path).unwrap_or_default();
    let format = own["clock"]["format"].as_str().unwrap_or_default();
    let found = CLOCKS.iter().find_map(|(name, known, _)| match format {
        own if own == *known => Some((*name, false)),
        own if own == twelve(known) => Some((*name, true)),
        _ => None,
    });
    found.ok_or_else(|| yours(CLOCK))
}

fn show_clock(name: &str, half: bool) -> Result<(), String> {
    let usual = CLOCKS[0];
    let found = CLOCKS.iter().find(|(own, ..)| *own == name);
    let (name, format, every) = *found.unwrap_or(&usual);
    if name == usual.0 && !half {
        return remove(CLOCK);
    }
    let format = if half {
        twelve(format)
    } else {
        format.to_string()
    };
    let clock = json!({"clock": {"format": format, "interval": every}});
    write(CLOCK, &clock)
}

fn clock() -> Result<String, String> {
    shown_clock().map(|(name, _)| name.to_string())
}

fn set_clock(value: &str) -> Result<(), String> {
    show_clock(value, shown_clock()?.1)
}

fn hours() -> Result<String, String> {
    let half = shown_clock()?.1;
    Ok(if half { HALF } else { WHOLE }.to_string())
}

fn set_side(half: bool) -> Result<(), String> {
    let target = paths::package("bar").join("side").join("12h.jsonc");
    let path = paths::yours(SIDE);
    match std::fs::read_link(&path) {
        Ok(own) if own != target => Ok(()),
        Err(_) if path.exists() => Ok(()),
        _ if half && target.is_file() => link(&target, SIDE),
        _ => remove(SIDE),
    }
}

fn set_lock(hours: &str) -> Result<(), String> {
    let mut conf = Conf::load("lock", "lock.conf");
    if conf.text("hours").is_none_or(|now| now == hours) {
        return Ok(());
    }
    let failed = |error| t("lock.conf can't be written: %s", &[&error]);
    conf.set("hours", hours).map_err(failed)
}

fn set_hours(value: &str) -> Result<(), String> {
    show_clock(shown_clock()?.0, value == HALF)?;
    set_side(value == HALF)?;
    set_lock(value)?;
    outside::set_gsettings(DESKTOP, HOURS, value)
}

fn bare(id: &str) -> &str {
    id.strip_suffix(".desktop").unwrap_or(id)
}

fn pins() -> Result<String, String> {
    let conf = Conf::load("desktop", "dock.conf");
    let pinned = conf.text("pinned").unwrap_or_default();
    let ids: Vec<&str> = pinned.split_whitespace().map(bare).collect();
    Ok(ids.join(" "))
}

fn set_pins(value: &str) -> Result<(), String> {
    Conf::load("desktop", "dock.conf")
        .set("pinned", value)
        .map_err(|error| failed(&paths::yours("desktop/dock.conf"), error))?;
    live::now(&[DOCK.to_string()])
}

fn pinnable() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = apps::all()
        .into_iter()
        .map(|app| (app.id, app.name))
        .collect();
    for id in pins().unwrap_or_default().split_whitespace() {
        if !found.iter().any(|(known, _)| known == id) {
            found.push((id.to_string(), id.to_string()));
        }
    }
    found
}
