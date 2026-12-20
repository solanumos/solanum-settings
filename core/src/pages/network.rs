use std::path::Path;

use solanum_common::bus::network::{Lock, Network, Saved};
use solanum_common::events::{Event, Kind as Asks};
use solanum_common::run;
use solanum_common::words::t;

use crate::job::Call;
use crate::list::{Action, Item};
use crate::network::{Net, why};
use crate::own::{Live, Own};
use crate::values::{NO, YES};

const MANAGER: &str = "/usr/sbin/NetworkManager";
const EDITOR: &str = "nm-connection-editor";
const WIFI: &str = "802-11-wireless";

pub const ROWS: &[Own] = &[Own {
    name: "network.wifi",
    here: installed,
    get: || {
        let on = Net::open()?.wifi()?;
        Ok(if on { YES } else { NO }.to_string())
    },
    set: |on| {
        let net = Net::asking()?;
        net.manager()
            .set_wifi(on == YES)
            .map_err(|error| why(&error))
    },
    choices: None,
}];

pub const LISTS: &[Live] = &[
    Live {
        name: "network.networks",
        here: installed,
        read: networks,
        act: act_on_network,
    },
    Live {
        name: "network.saved",
        here: installed,
        read: saved,
        act: |call| forget(&Net::asking()?, call.item),
    },
];

fn installed() -> bool {
    Path::new(MANAGER).is_file()
}

fn wifi_saved(net: &Net) -> Result<Vec<Saved>, String> {
    let mut saved = net.saved()?;
    saved.retain(|each| each.kind == WIFI);
    Ok(saved)
}

fn forgets(name: &str) -> Action {
    let question = t("Forget %s, with its password?", &[&name]);
    Action::new("forget", &t("Forget", &[])).sure(&question)
}

fn connects() -> Action {
    Action::new("connect", &t("Connect", &[]))
}

fn disconnects() -> Action {
    Action::new("disconnect", &t("Disconnect", &[]))
}

fn network(network: &Network, saved: bool, address: Option<&str>) -> Item {
    let signal = t("signal %s%%", &[&network.strength]);
    let item = Item::new(&network.ssid, &network.ssid);
    if network.active {
        let address = address.map_or(String::new(), |address| format!("{address}, "));
        let item = item.detail(&format!("{address}{signal}"));
        let item = item.value(&t("Connected", &[])).does(disconnects());
        return if saved {
            item.does(forgets(&network.ssid))
        } else {
            item
        };
    }
    if saved {
        let item = item.detail(&t("Saved, %s", &[&signal]));
        return item.does(connects()).does(forgets(&network.ssid));
    }
    let (words, join) = match network.lock {
        Lock::Open => (
            t("Open, %s", &[&signal]),
            Action::new("join", &t("Join", &[])),
        ),
        Lock::Password | Lock::Wpa3 => (
            t("Needs a password, %s", &[&signal]),
            Action::new("join", &t("Join", &[]))
                .password(&t("The password for %s", &[&network.ssid])),
        ),
        Lock::Enterprise | Lock::Old => (
            t("Needs more than a password, %s", &[&signal]),
            Action::new("edit", &t("Set up", &[])),
        ),
    };
    item.detail(&words).does(join)
}

fn networks() -> Result<Vec<Item>, String> {
    let net = Net::open()?;
    let device = net.adapter()?;
    if !net.wifi()? {
        return Err(t("Wi-Fi is off", &[]));
    }
    net.look_around(&device);
    let found = net.manager().networks(&device);
    let found = found.map_err(|error| why(&error))?;
    let saved = wifi_saved(&net)?;
    let address = net.address(&device);
    let known = |network: &Network| saved.iter().any(|each| each.ssid == network.ssid);
    Ok(found
        .iter()
        .map(|each| network(each, known(each), address.as_deref()))
        .collect())
}

fn saved() -> Result<Vec<Item>, String> {
    let net = Net::open()?;
    let all = wifi_saved(&net)?;
    let item = |each: &Saved| Item::new(&each.uuid, &each.id).does(forgets(&each.id));
    Ok(all.iter().map(item).collect())
}

fn forget(net: &Net, uuid: &str) -> Result<(), String> {
    let saved = net.saved()?;
    let found = saved.iter().find(|each| each.uuid == uuid);
    let found = found.ok_or_else(|| t("That one isn't saved any more", &[]))?;
    net.manager().forget(found).map_err(|error| why(&error))
}

fn edit() -> Result<(), String> {
    run::detach(EDITOR, &[] as &[&str])
        .map_err(|error| t("%s didn't start: %s", &[&EDITOR, &error]))
}

fn join_hidden(call: &Call) -> Result<(), String> {
    let question = t(
        "The password for %s, or nothing if it has none",
        &[&call.text],
    );
    let Some(password) = (call.talk.ask)(&Event::new(Asks::Password, &question)) else {
        return Ok(());
    };
    call.busy(&t("Joining", &[]));
    Net::asking()?.join_hidden(call.text, &password)
}

fn act_on_network(call: &Call) -> Result<(), String> {
    match call.action {
        "hidden" => return join_hidden(call),
        "edit" => return edit(),
        _ => {}
    }
    let net = Net::asking()?;
    let device = net.adapter()?;
    let saved = wifi_saved(&net)?;
    let saved = saved.iter().find(|each| each.ssid == call.item);
    match (call.action, saved) {
        ("disconnect", _) => {
            let left = net.manager().disconnect(&device);
            left.map_err(|error| why(&error))
        }
        ("forget", Some(saved)) => forget(&net, &saved.uuid),
        ("connect", Some(saved)) => {
            call.busy(&t("Connecting", &[]));
            net.start(&saved.path, &device.path, call.item)
        }
        ("join", _) => {
            let network = net.network(&device, call.item)?;
            let password = Some(call.text).filter(|text| !text.is_empty());
            call.busy(&t("Joining", &[]));
            let joined = net.manager().join(&device, &network, password);
            joined.map(drop).map_err(|error| why(&error))
        }
        _ => Err(t("%s isn't saved any more", &[&call.item])),
    }
}
