use std::collections::HashSet;
use std::path::Path;

use solanum_common::run;
use solanum_common::status::Status;
use solanum_common::words::t;

use super::home;
use crate::here::on_path;
use crate::job::{self, Call};
use crate::json;
use crate::list::{Action, Item};
use crate::own::Live;
use crate::parts::{self, Camera, Dock, Part, read};

const SECURE_BOOT: &str =
    "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
const FIRMWARE: &str = "/sys/firmware/efi";
const BOARD: &str = "/sys/class/dmi/id";
const ON: u8 = 1;
const TENTHS: i64 = 10;

pub const LISTS: &[Live] = &[
    Live {
        name: "hardware.graphics",
        here: || on_path("lspci"),
        read: || listed(Part::graphics, card),
        inside: None,
        act: |_| Ok(()),
    },
    Live {
        name: "hardware.undriven",
        here: || on_path("lspci"),
        read: || listed(Part::undriven, undriven),
        inside: None,
        act: |_| Ok(()),
    },
    Live {
        name: "hardware.cameras",
        here: || !parts::cameras().is_empty(),
        read: || Ok(parts::cameras().iter().map(camera).collect()),
        inside: Some(picture),
        act: act_on_camera,
    },
    Live {
        name: "hardware.docks",
        here: || on_path("boltctl"),
        read: || Ok(parts::docks()?.iter().map(dock).collect()),
        inside: None,
        act: act_on_dock,
    },
    Live {
        name: "hardware.details",
        here: || true,
        read: || Ok(details()),
        inside: None,
        act: |_| Ok(()),
    },
];

fn listed(wanted: fn(&Part) -> bool, item: fn(&Part) -> Item) -> Result<Vec<Item>, String> {
    let parts = parts::parts()?;
    Ok(parts.iter().filter(|part| wanted(part)).map(item).collect())
}

fn card(part: &Part) -> Item {
    let item = Item::new(&part.slot, &part.name());
    if part.driver.is_empty() {
        let mut item = item.detail(&t("No driver, so it does nothing", &[]));
        item.mark = Some(Status::Warn);
        return item;
    }
    item.detail(&t("Its driver is %s", &[&part.driver]))
}

fn undriven(part: &Part) -> Item {
    let mut item = Item::new(&part.slot, &part.name()).detail(&part.kind);
    item.mark = Some(Status::Warn);
    item
}

fn viewer(node: &str) -> Option<Vec<String>> {
    if on_path("snapshot") {
        return Some(json::command("snapshot", &[]));
    }
    let picture = format!("av://v4l2:/dev/{node}");
    let quick = ["--profile=low-latency", "--untimed", &picture];
    on_path("mpv").then(|| json::command("mpv", &quick))
}

fn camera(camera: &Camera) -> Item {
    let mut item = Item::new(&camera.node, &camera.name);
    if viewer(&camera.node).is_some() {
        item = item.does(Action::new("see", &t("See the picture", &[])));
    }
    if parts::light(&camera.node).is_some() {
        item = item.does(Action::inside(&t("Brightness", &[])));
    }
    item
}

fn picture(node: &str) -> Result<Vec<Item>, String> {
    let none = || t("This camera's brightness can't be changed", &[]);
    let light = parts::light(node).ok_or_else(none)?;
    let steps = (0..=TENTHS).map(|step| step * TENTHS);
    let steps = steps.map(|step| (step.to_string(), format!("{step}%")));
    let label = t("Brightness", &[]);
    let now = light.percent().to_string();
    let item = Item::choice("brightness", &label, steps.collect(), &now);
    let help = "Until it's unplugged or the computer restarts";
    Ok(vec![item.detail(&t(help, &[]))])
}

fn act_on_camera(call: &Call) -> Result<(), String> {
    let mut cameras = parts::cameras().into_iter();
    let camera = cameras.find(|camera| camera.node == call.item);
    let camera = camera.ok_or_else(|| t("%s isn't plugged in any more", &[&call.item]))?;
    if call.action == "see" {
        let none = || t("No app here shows a camera's picture", &[]);
        let command = viewer(&camera.node).ok_or_else(none)?;
        return run::detach(&command[0], &command[1..])
            .map_err(|error| t("%s didn't start: %s", &[&command[0], &error]));
    }
    let light = parts::light(&camera.node);
    let percent = call.text.parse::<i64>().ok();
    let (Some(light), Some(percent)) = (light, percent) else {
        return Err(t("This camera's brightness can't be changed", &[]));
    };
    let value = format!("brightness={}", light.at(percent));
    let device = format!("/dev/{}", camera.node);
    job::plain(
        &json::command("v4l2-ctl", &["-d", &device, "--set-ctrl", &value]),
        None,
    )
}

fn dock(dock: &Dock) -> Item {
    let name = parts::named(&dock.maker, &dock.name);
    let item = Item::new(&dock.id, &name);
    let kept = !dock.stored.is_empty() && dock.stored != "no";
    let works = dock.status.contains("authorized");
    let (words, action, label) = match (kept, works) {
        (true, true) => ("Works", "forget", "Forget"),
        (true, false) => ("Works whenever it's plugged in", "forget", "Forget"),
        (false, true) => ("Works until it's unplugged", "enroll", "Always allow"),
        (false, false) => ("Does nothing until you allow it", "enroll", "Allow"),
    };
    let item = item.detail(&t(words, &[]));
    let action = Action::new(action, &t(label, &[]));
    if !kept {
        return item.does(action);
    }
    item.does(action.sure(&t("Forget %s? It asks again next time.", &[&name])))
}

fn act_on_dock(call: &Call) -> Result<(), String> {
    let docks = parts::docks()?;
    if !docks.iter().any(|dock| dock.id == call.item) {
        return Err(t("%s isn't there any more", &[&call.item]));
    }
    job::plain(&json::command("boltctl", &[call.action, call.item]), None)
}

fn board(name: &str) -> String {
    read(&Path::new(BOARD).join(name))
}

fn cores() -> String {
    let text = read(Path::new("/proc/cpuinfo"));
    let threads = text.split("\n\n").filter(|block| !block.trim().is_empty());
    let place = |block: &str| ["physical id", "core id"].map(|key| home::field(block, key, ':'));
    let places: Vec<_> = threads.map(place).collect();
    let cores: HashSet<_> = places.iter().collect();
    match cores.len() {
        0 | 1 => places.len().to_string(),
        cores => t("%d, with %d threads", &[&cores, &places.len()]),
    }
}

fn secure_boot() -> String {
    if !Path::new(FIRMWARE).is_dir() {
        return t(
            "Not here: this computer starts the old way, through its BIOS",
            &[],
        );
    }
    match std::fs::read(SECURE_BOOT)
        .ok()
        .and_then(|bytes| bytes.last().copied())
    {
        Some(ON) => t("On", &[]),
        Some(_) => t("Off", &[]),
        None => String::new(),
    }
}

fn details() -> Vec<Item> {
    let pair = |first: &str, second: &str| {
        let words = [board(first), board(second)];
        let words: Vec<&str> = words
            .iter()
            .map(String::as_str)
            .filter(|word| !word.is_empty())
            .collect();
        words.join(", ")
    };
    let facts = [
        ("model", "Model", home::model()),
        ("processor", "Processor", home::processor()),
        ("cores", "Cores", cores()),
        ("memory", "Memory", home::memory()),
        ("board", "Board", pair("board_vendor", "board_name")),
        ("firmware", "Firmware", pair("bios_version", "bios_date")),
        ("secure-boot", "Secure Boot", secure_boot()),
        (
            "kernel",
            "Kernel",
            read(Path::new("/proc/sys/kernel/osrelease")),
        ),
    ];
    let known = facts.into_iter().filter(|(_, _, value)| !value.is_empty());
    known
        .map(|(id, label, value)| Item::new(id, &t(label, &[])).value(&value))
        .collect()
}
