use std::io;
use std::path::PathBuf;

use solanum_common::run::Limit;
use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::audio::{self, Device, Way};
use crate::here::on_path;
use crate::job::Call;
use crate::list::{Action, Item};
use crate::own::{Live, Own};
use crate::values::{NO, YES};
use crate::{outside, tones, units, words};

const PLAY: &str = "pw-play";
const RECORD: &str = "pw-record";
const LISTEN: &str = "4";
const MINUTE: u64 = 60;
const TIMED_OUT: i32 = 124;
const CHAIN: &str = "filter-chain.service";
const CLEAN: &str = "60-solanum-clean-microphone.conf";
const CLEANS: &str = r#"context.modules = [
  {
    name = libpipewire-module-echo-cancel
    flags = [ nofail ]
    args = {
      monitor.mode = true
      source.props = {
        node.name = "solanum_clean_microphone"
        node.description = "Microphone without background noise"
      }
    }
  }
]
"#;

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
    Own {
        name: "sound.clean",
        here: || true,
        get: || Ok(yes_no(chains().join(CLEAN).is_file())),
        set: |on| clean(on == YES),
        choices: None,
    },
];

pub const LISTS: &[Live] = &[
    Live {
        name: "sound.outputs",
        here: heard,
        read: || items(Way::Out),
        inside: None,
        act: |call| match call.action {
            "test" => play_sides(call),
            _ => Way::Out.choose(call.item),
        },
    },
    Live {
        name: "sound.inputs",
        here: heard,
        read: || items(Way::In),
        inside: None,
        act: |call| match call.action {
            "test" => listen(call),
            _ => Way::In.choose(call.item),
        },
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

fn play(file: &str) -> Result<(), String> {
    outside::run_within(MINUTE, PLAY, &[file]).map(drop)
}

fn play_sides(call: &Call) -> Result<(), String> {
    call.busy(&t("The left speaker, then the right", &[]));
    let folder = paths::cache();
    let file = folder.join("left-then-right.wav");
    if !file.is_file() {
        std::fs::create_dir_all(&folder)
            .and_then(|()| fs::write(&file, &tones::left_then_right()))
            .map_err(|error| t("%s couldn't be changed: %s", &[&file.display(), &error]))?;
    }
    play(&file.to_string_lossy())
}

fn record(file: &str) -> Result<(), String> {
    let output = Limit::secs(MINUTE)
        .capture("timeout", &["--signal=INT", LISTEN, RECORD, file])
        .map_err(|error| t("%s didn't run: %s", &[&RECORD, &error]))?;
    match output.code {
        Some(0 | TIMED_OUT) => Ok(()),
        _ => Err(outside::why(RECORD, &output)),
    }
}

fn listen(call: &Call) -> Result<(), String> {
    let file = paths::runtime().join(format!("microphone-{}.wav", std::process::id()));
    let folder = file.parent().map_or(Ok(()), std::fs::create_dir_all);
    folder.map_err(|error| t("%s couldn't be changed: %s", &[&file.display(), &error]))?;
    let name = file.to_string_lossy();
    call.busy(&t(
        "Speak now: you'll hear these %s seconds again",
        &[&LISTEN],
    ));
    let recorded = record(&name);
    let played = recorded.and_then(|()| {
        call.busy(&t("Playing it back", &[]));
        play(&name)
    });
    let _ = std::fs::remove_file(&file);
    played
}

fn chains() -> PathBuf {
    let home = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let home = home.filter(|path| path.is_absolute());
    let home = home.unwrap_or_else(|| paths::home().join(".config"));
    home.join("pipewire/filter-chain.conf.d")
}

fn clean(on: bool) -> Result<(), String> {
    let (folder, file) = (chains(), chains().join(CLEAN));
    let changed = if on {
        std::fs::create_dir_all(&folder).and_then(|()| fs::write(&file, CLEANS.as_bytes()))
    } else {
        match std::fs::remove_file(&file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    };
    changed.map_err(|error| t("%s couldn't be changed: %s", &[&file.display(), &error]))?;
    let mut left = std::fs::read_dir(&folder).into_iter().flatten();
    if left.next().is_none() {
        return units::disable(CHAIN);
    }
    units::enable(CHAIN)?;
    units::restart(CHAIN)
}
