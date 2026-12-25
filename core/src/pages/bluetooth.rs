use std::io::{self, ErrorKind};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use solanum_common::bus::Bus;
use solanum_common::bus::bluez::{Adapter, Bluez, Device};
use solanum_common::words::t;

use crate::here::RFKILL;
use crate::job::Call;
use crate::list::{Action, Item};
use crate::own::{Live, Own};
use crate::values::{NO, YES};
use crate::{buses, radios, words};

const DAEMONS: [&str; 2] = ["/usr/libexec/bluetooth/bluetoothd", "/usr/sbin/bluetoothd"];
const ADAPTERS: &str = "/sys/class/bluetooth";
const SERVICE: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const ALIAS: &str = "Alias";
const VISIBLE: &str = "Discoverable";
const LOOKING: Duration = Duration::from_secs(30);
const TICK: Duration = Duration::from_millis(200);
const KINDS: [(&str, &str); 10] = [
    ("audio-head", "Headphones"),
    ("audio", "Speaker"),
    ("input-keyboard", "Keyboard"),
    ("input-mouse", "Mouse"),
    ("input-gaming", "Game controller"),
    ("input-tablet", "Drawing tablet"),
    ("phone", "Phone"),
    ("computer", "Computer"),
    ("printer", "Printer"),
    ("camera", "Camera"),
];

pub const ROWS: &[Own] = &[
    Own {
        name: "bluetooth.on",
        here: installed,
        get: || Blue::open().map(|blue| yes_no(blue.adapter.powered)),
        set: |on| power(on == YES),
        choices: None,
    },
    Own {
        name: "bluetooth.name",
        here: installed,
        get: || Blue::open().map(|blue| blue.adapter.name),
        set: |name| {
            let blue = Blue::open()?;
            blue.set(&blue.adapter.path, ADAPTER, ALIAS, name)
        },
        choices: None,
    },
    Own {
        name: "bluetooth.visible",
        here: installed,
        get: || {
            let blue = Blue::open()?;
            let path = &blue.adapter.path;
            let seen: bool = blue
                .bus
                .property(SERVICE, path, ADAPTER, VISIBLE)
                .map_err(|error| why(&error))?;
            Ok(yes_no(seen))
        },
        set: |on| {
            let blue = Blue::open()?;
            blue.set(&blue.adapter.path, ADAPTER, VISIBLE, on == YES)
        },
        choices: None,
    },
];

pub const LISTS: &[Live] = &[
    Live {
        name: "bluetooth.devices",
        here: installed,
        read: || Blue::open()?.items(true, yours),
        inside: None,
        act: act_on_yours,
    },
    Live {
        name: "bluetooth.near",
        here: installed,
        read: || Blue::open()?.items(false, near),
        inside: None,
        act: |call| match call.action {
            "look" => look(call),
            _ => pair(call),
        },
    },
];

struct Blue {
    bus: Bus,
    bluez: Bluez,
    adapter: Adapter,
}

fn installed() -> bool {
    DAEMONS.iter().any(|daemon| Path::new(daemon).is_file())
}

fn yes_no(on: bool) -> String {
    if on { YES } else { NO }.to_string()
}

fn plugged() -> bool {
    let adapters = std::fs::read_dir(ADAPTERS);
    adapters.is_ok_and(|mut adapters| adapters.next().is_some())
}

fn why(error: &io::Error) -> String {
    buses::why(
        error,
        &t(
            "Bluetooth isn't running. `sudo systemctl start bluetooth` starts it",
            &[],
        ),
    )
}

fn refused(name: &str, error: &io::Error) -> String {
    let said = error.to_string();
    let says = |words: &[&str]| words.iter().any(|word| said.contains(word));
    if error.kind() == ErrorKind::TimedOut {
        t("%s didn't answer in time", &[&name])
    } else if says(&["page-timeout", "Host is down", "connection-abort"]) {
        t("%s doesn't answer: is it on, and near?", &[&name])
    } else if says(&["Authentication", "Canceled", "Rejected"]) {
        t("%s didn't accept the pairing", &[&name])
    } else {
        why(error)
    }
}

impl Blue {
    fn open() -> Result<Blue, String> {
        let bus = buses::system()?;
        let bluez = Bluez::new(&bus);
        let none = || t("This computer has no Bluetooth adapter", &[]);
        let all = bluez.adapters().map_err(|error| match plugged() {
            true => why(&error),
            false => none(),
        })?;
        let first = all.into_iter().next();
        let adapter = first.ok_or_else(none)?;
        Ok(Blue {
            bus,
            bluez,
            adapter,
        })
    }

    fn set<'v>(
        &self,
        path: &str,
        interface: &str,
        name: &str,
        value: impl Into<solanum_common::bus::zbus::zvariant::Value<'v>>,
    ) -> Result<(), String> {
        self.bus
            .set(SERVICE, path, interface, name, value)
            .map_err(|error| why(&error))
    }

    fn devices(&self) -> Result<Vec<Device>, String> {
        let mut all = self.bluez.devices().map_err(|error| why(&error))?;
        all.retain(|device| device.adapter == self.adapter.path);
        Ok(all)
    }

    fn items(&self, paired: bool, item: fn(&Device) -> Item) -> Result<Vec<Item>, String> {
        if !self.adapter.powered {
            return Err(t("Bluetooth is off", &[]));
        }
        let mut all = self.devices()?;
        all.retain(|device| device.paired == paired && (paired || named(device)));
        Ok(all.iter().map(item).collect())
    }

    fn device(&self, address: &str) -> Result<Device, String> {
        let all = self.devices()?;
        let found = all.into_iter().find(|device| device.address == address);
        found.ok_or_else(|| t("It isn't near any more", &[]))
    }
}

fn power(on: bool) -> Result<(), String> {
    if on && Path::new(RFKILL).exists() {
        radios::unblock_bluetooth()?;
    }
    let blue = Blue::open()?;
    let done = blue.bluez.power(&blue.adapter, on);
    done.map_err(|error| why(&error))
}

fn named(device: &Device) -> bool {
    !device.name.is_empty() && device.name.replace('-', ":") != device.address
}

fn kind(device: &Device) -> String {
    let found = KINDS.iter().find(|(icon, _)| device.icon.starts_with(icon));
    found.map_or(String::new(), |(_, kind)| t(kind, &[]))
}

fn yours(device: &Device) -> Item {
    let battery = device.battery.map(|level| t("battery %s%%", &[&level]));
    let detail = [Some(kind(device)), battery];
    let detail: Vec<String> = detail.into_iter().flatten().collect();
    let detail: Vec<&str> = detail
        .iter()
        .map(String::as_str)
        .filter(|word| !word.is_empty())
        .collect();
    let item =
        Item::new(&device.address, &device.name).detail(&words::sentence(&detail.join(", ")));
    let item = if device.connected {
        let leave = Action::new("disconnect", &t("Disconnect", &[]));
        item.now(&t("Connected", &[])).does(leave)
    } else {
        item.does(Action::new("connect", &t("Connect", &[])))
    };
    let question = t(
        "Forget %s? You'd have to pair it again to use it",
        &[&device.name],
    );
    let rename = t("A new name for %s", &[&device.name]);
    item.does(Action::new("rename", &t("Rename", &[])).text(&rename, &device.name))
        .does(Action::new("forget", &t("Forget", &[])).sure(&question))
}

fn near(device: &Device) -> Item {
    let item = Item::new(&device.address, &device.name).detail(&kind(device));
    item.does(Action::new("pair", &t("Pair", &[])))
}

fn act_on_yours(call: &Call) -> Result<(), String> {
    let blue = Blue::open()?;
    let device = blue.device(call.item)?;
    let done = match call.action {
        "connect" => {
            call.busy(&t("Connecting", &[]));
            blue.bluez.connect(&device)
        }
        "disconnect" => blue.bluez.disconnect(&device),
        "rename" => return blue.set(&device.path, DEVICE, ALIAS, call.text),
        _ => blue.bluez.forget(&device),
    };
    done.map_err(|error| refused(&device.name, &error))
}

fn look(call: &Call) -> Result<(), String> {
    let blue = Blue::open()?;
    if !blue.adapter.powered {
        return Err(t("Bluetooth is off", &[]));
    }
    let failed = |error: io::Error| why(&error);
    blue.bluez.discover(&blue.adapter, true).map_err(failed)?;
    call.busy(&t("Looking: put the device in pairing mode", &[]));
    let until = Instant::now() + LOOKING;
    while Instant::now() < until && !(call.talk.stopped)() {
        thread::sleep(TICK);
    }
    blue.bluez.discover(&blue.adapter, false).map_err(failed)
}

fn pair(call: &Call) -> Result<(), String> {
    let blue = Blue::open()?;
    let device = blue.device(call.item)?;
    let failed = |error: io::Error| refused(&device.name, &error);
    call.busy(&t("Pairing", &[]));
    blue.bluez.pair(&device).map_err(failed)?;
    blue.bluez.trust(&device, true).map_err(failed)?;
    call.busy(&t("Connecting", &[]));
    blue.bluez.connect(&device).map_err(failed)
}
