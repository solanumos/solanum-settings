use solanum_common::sway::Sway;
use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::devices::{self, TABLET};
use crate::own::Own;
use crate::values::{NO, YES};
use crate::{lines, live};

const FILE: &str = "sway/trackpoint.conf";
const MOUSE: &str = "sway/input.conf";
const MOUSE_SPEED: &str = "input type:pointer pointer_accel %s";
const MOUSE_FLAT: &str = "sway/mouse-flat.conf";
const SPEED: &str = "pointer_accel";
const PROFILE: &str = "accel_profile";
const SCROLL: &str = "scroll_method";
const ONTO: &str = "input type:tablet_tool map_to_output \"%s\"";
const EVERYWHERE: &str = "*";
const UNKNOWN: &str = "Unknown";
const MOST: u64 = 64 * 1024;

pub const ROWS: &[Own] = &[
    Own {
        name: "trackpoint.speed",
        here: devices::has_trackpoint,
        get: speed,
        set: |speed| keep(SPEED, speed),
        choices: None,
    },
    Own {
        name: "trackpoint.acceleration",
        here: devices::has_trackpoint,
        get: acceleration,
        set: |on| keep(PROFILE, if on == YES { "adaptive" } else { "flat" }),
        choices: None,
    },
    Own {
        name: "trackpoint.scroll",
        here: devices::has_trackpoint,
        get: || {
            Ok(if kept(SCROLL)?.as_deref() == Some("none") {
                NO
            } else {
                YES
            }
            .to_string())
        },
        set: |on| keep(SCROLL, if on == YES { "on_button_down" } else { "none" }),
        choices: None,
    },
    Own {
        name: "tablet.screen",
        here: || devices::has(TABLET) == Some(true),
        get: || Ok(lines::value(MOUSE, ONTO).unwrap_or_else(|| EVERYWHERE.to_string())),
        set: set_screen,
        choices: Some(screens),
    },
];

fn line(stick: &str, what: &str) -> String {
    format!("input \"{stick}\" {what} %s")
}

fn kept(what: &str) -> Result<Option<String>, String> {
    let sticks = devices::trackpoints()?;
    let mut lines = sticks.iter().map(|stick| line(stick, what));
    Ok(lines.find_map(|line| lines::value(FILE, &line)))
}

fn keep(what: &str, value: &str) -> Result<(), String> {
    for stick in devices::trackpoints()? {
        let line = line(&stick, what);
        lines::set(FILE, &line, value)?;
        live::now(&[line.replace("%s", value)])?;
    }
    Ok(())
}

pub fn own_lines() -> Vec<String> {
    let text = fs::read_text(&paths::yours(FILE), MOST).unwrap_or_default();
    let ours = text.lines().filter(|line| line.starts_with("input \""));
    ours.map(str::to_string).collect()
}

fn speed() -> Result<String, String> {
    let speed = kept(SPEED)?.or_else(|| lines::value(MOUSE, MOUSE_SPEED));
    Ok(speed.unwrap_or_else(|| "0".to_string()))
}

fn acceleration() -> Result<String, String> {
    let flat = match kept(PROFILE)? {
        Some(profile) => profile == "flat",
        None => paths::yours(MOUSE_FLAT).exists(),
    };
    Ok(if flat { NO } else { YES }.to_string())
}

fn screens() -> Vec<(String, String)> {
    let outputs = Sway::connect().and_then(|mut sway| sway.outputs());
    let named = outputs.into_iter().flatten().map(|output| {
        let known = [output.make, output.model];
        let known: Vec<String> = known.into_iter().filter(|word| word != UNKNOWN).collect();
        let label = match known.join(" ") {
            known if known.is_empty() => output.name.clone(),
            known => format!("{}, {known}", output.name),
        };
        (output.name, label)
    });
    let all = (EVERYWHERE.to_string(), t("All screens", &[]));
    [all].into_iter().chain(named).collect()
}

fn set_screen(screen: &str) -> Result<(), String> {
    lines::set(MOUSE, ONTO, screen)?;
    live::now(&[ONTO.replace("%s", screen)])
}
