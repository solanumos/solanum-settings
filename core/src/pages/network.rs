use std::path::Path;

use solanum_common::bus::network::{Device, Kind, Lock, Network, Saved};
use solanum_common::run;
use solanum_common::words::t;

use crate::job::Call;
use crate::list::{Action, Item};
use crate::network::{Net, why};
use crate::own::{Live, Own};
use crate::pages::known;
use crate::question::Asks;
use crate::values::{NO, YES};

const MANAGER: &str = "/usr/sbin/NetworkManager";
const EDITOR: &str = "nm-connection-editor";
const WIFI: &str = "802-11-wireless";
const TUNNELS: [&str; 2] = ["vpn", "wireguard"];
const ANY: &str = "/";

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
        inside: Some(|ssid| known::settings(&uuid(ssid)?)),
        act: act_on_network,
    },
    Live {
        name: "network.saved",
        here: installed,
        read: saved,
        inside: Some(known::settings),
        act: |call| match call.action {
            "forget" => forget(&Net::asking()?, call.item),
            _ => known::act(call, call.item),
        },
    },
    Live {
        name: "network.wired",
        here: installed,
        read: wired,
        inside: None,
        act: act_on_wire,
    },
    Live {
        name: "network.vpns",
        here: installed,
        read: tunnels,
        inside: None,
        act: act_on_tunnel,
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

fn kept(item: Item, name: &str) -> Item {
    let item = match known::here() {
        true => item.does(Action::inside(&t("Settings", &[]))),
        false => item,
    };
    item.does(forgets(name))
}

fn joins(network: &Network) -> (String, Action) {
    let signal = t("signal %s%%", &[&network.strength]);
    let name = &network.ssid;
    let join = Action::new("join", &t("Join", &[]));
    let edit = Action::new("edit", &t("Set up", &[]));
    match network.lock {
        Lock::Open => (t("Open, %s", &[&signal]), join),
        Lock::Password | Lock::Wpa3 => (
            t("Needs a password, %s", &[&signal]),
            join.password(&t("The password for %s", &[name])),
        ),
        Lock::Enterprise if known::here() => {
            let sign_in = Action::new("sign-in", &t("Sign in", &[]));
            let question = t("Your username on %s", &[name]);
            let words = t("Needs a username, %s", &[&signal]);
            (words, sign_in.text(&question, ""))
        }
        Lock::Enterprise => (t("Needs a username, %s", &[&signal]), edit),
        Lock::Old => (t("Easily broken (WEP), %s", &[&signal]), edit),
    }
}

fn network(network: &Network, saved: bool, address: Option<&str>) -> Item {
    let signal = t("signal %s%%", &[&network.strength]);
    let item = Item::new(&network.ssid, &network.ssid);
    if network.active {
        let address = address.map_or(String::new(), |address| format!("{address}, "));
        let item = item.detail(&format!("{address}{signal}"));
        let item = item.value(&t("Connected", &[])).does(disconnects());
        return match saved {
            true => kept(item, &network.ssid),
            false => item,
        };
    }
    if saved {
        let item = item.detail(&t("Saved, %s", &[&signal]));
        return kept(item.does(connects()), &network.ssid);
    }
    let (words, join) = joins(network);
    item.detail(&words).does(join)
}

fn networks() -> Result<Vec<Item>, String> {
    let net = Net::open()?;
    let device = net.adapter()?;
    if net.switched_off() {
        return Err(t("Wi-Fi is off with the computer's own switch", &[]));
    }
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
    let item = |each: &Saved| kept(Item::new(&each.uuid, &each.id), &each.id);
    Ok(all.iter().map(item).collect())
}

fn uuid(ssid: &str) -> Result<String, String> {
    let saved = wifi_saved(&Net::open()?)?;
    let found = saved.into_iter().find(|each| each.ssid == ssid);
    let found = found.ok_or_else(|| t("%s isn't saved any more", &[&ssid]))?;
    Ok(found.uuid)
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
    let Some(password) = call.ask(Asks::Password, &question, &[]) else {
        return Ok(());
    };
    call.busy(&t("Joining", &[]));
    Net::asking()?.join_hidden(call.text, &password)
}

fn act_on_network(call: &Call) -> Result<(), String> {
    match call.action {
        "hidden" => return join_hidden(call),
        "sign-in" => return known::sign_in(call, call.item),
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
        _ => known::act(call, &uuid(call.item)?),
    }
}

fn wire(net: &Net, device: &Device) -> Item {
    let item = Item::new(&device.name, &device.name);
    if device.connected {
        let detail = [Some(device.connection.clone()), net.address(device)];
        let detail: Vec<String> = detail.into_iter().flatten().collect();
        let item = item.detail(&detail.join(", "));
        return item.value(&t("Connected", &[])).does(disconnects());
    }
    if net.unplugged(device) {
        return item.value(&t("No cable", &[]));
    }
    item.does(connects())
}

fn wired() -> Result<Vec<Item>, String> {
    let net = Net::open()?;
    let devices = net.devices(Kind::Wired)?;
    Ok(devices.iter().map(|device| wire(&net, device)).collect())
}

fn act_on_wire(call: &Call) -> Result<(), String> {
    let net = Net::asking()?;
    let devices = net.devices(Kind::Wired)?;
    let device = devices.iter().find(|device| device.name == call.item);
    let device = device.ok_or_else(|| t("%s isn't there any more", &[&call.item]))?;
    if call.action == "disconnect" {
        let left = net.manager().disconnect(device);
        return left.map_err(|error| why(&error));
    }
    call.busy(&t("Connecting", &[]));
    net.start(ANY, &device.path, &device.name)
}

fn tunnel(net: &Net, saved: &Saved) -> Item {
    let kind = match saved.kind.as_str() {
        "wireguard" => "WireGuard".to_string(),
        _ => t("VPN", &[]),
    };
    let item = Item::new(&saved.uuid, &saved.id).detail(&kind);
    let item = match net.active(saved) {
        Some(_) => item.value(&t("Connected", &[])).does(disconnects()),
        None => item.does(connects()),
    };
    item.does(forgets(&saved.id))
}

fn tunnels() -> Result<Vec<Item>, String> {
    let net = Net::open()?;
    let mut saved = net.saved()?;
    saved.retain(|each| TUNNELS.contains(&each.kind.as_str()));
    Ok(saved.iter().map(|each| tunnel(&net, each)).collect())
}

fn act_on_tunnel(call: &Call) -> Result<(), String> {
    let net = Net::asking()?;
    if call.action == "forget" {
        return forget(&net, call.item);
    }
    let saved = net.saved()?;
    let saved = saved.iter().find(|each| each.uuid == call.item);
    let saved = saved.ok_or_else(|| t("That one isn't saved any more", &[]))?;
    if call.action == "connect" {
        call.busy(&t("Connecting", &[]));
        return net.start(&saved.path, ANY, &saved.id);
    }
    net.active(saved).map_or(Ok(()), |active| net.end(&active))
}
