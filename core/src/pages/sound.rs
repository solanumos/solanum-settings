use solanum_common::words::t;

use crate::audio::{self, Device, Way};
use crate::here::on_path;
use crate::list::{Action, Item};
use crate::own::{Live, Own};
use crate::values::{NO, YES};
use crate::words;

pub const ROWS: &[Own] = &[
    Own {
        name: "sound.volume",
        here: heard,
        get: || Way::Out.used().map(|device| device.percent.to_string()),
        set: |percent| Way::Out.set_volume(percent),
        choices: None,
    },
    Own {
        name: "sound.mute",
        here: heard,
        get: || Way::Out.used().map(|device| yes_no(device.muted)),
        set: |on| Way::Out.mute(on == YES),
        choices: None,
    },
    Own {
        name: "sound.microphone",
        here: heard,
        get: || Way::In.used().map(|device| device.percent.to_string()),
        set: |percent| Way::In.set_volume(percent),
        choices: None,
    },
    Own {
        name: "sound.microphone-mute",
        here: heard,
        get: || Way::In.used().map(|device| yes_no(device.muted)),
        set: |on| Way::In.mute(on == YES),
        choices: None,
    },
];

pub const LISTS: &[Live] = &[
    Live {
        name: "sound.outputs",
        here: heard,
        read: || items(Way::Out),
        act: |call| Way::Out.choose(call.item),
    },
    Live {
        name: "sound.inputs",
        here: heard,
        read: || items(Way::In),
        act: |call| Way::In.choose(call.item),
    },
];

fn heard() -> bool {
    on_path(audio::PROGRAM)
}

fn yes_no(on: bool) -> String {
    if on { YES } else { NO }.to_string()
}

fn item(device: &Device) -> Item {
    let loud = if device.muted {
        t("muted", &[])
    } else {
        format!("{}%", device.percent)
    };
    let detail = match device.port.as_str() {
        "" => loud,
        port => format!("{port}, {loud}"),
    };
    let item = Item::new(&device.name, &device.label).detail(&words::sentence(&detail));
    if device.used {
        item.value(&t("In use", &[]))
    } else {
        item.does(Action::new("use", &t("Use", &[])))
    }
}

fn items(way: Way) -> Result<Vec<Item>, String> {
    Ok(way.devices()?.iter().map(item).collect())
}
