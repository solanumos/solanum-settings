use std::path::Path;

use solanum_common::events::{Event, Kind};
use solanum_common::fs;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::desktop;
use crate::folders::{self, Share, shares_in};
use crate::here::on_path;
use crate::job::{self, Call, Talk};
use crate::json;
use crate::list::{Action, Item};
use crate::own::{Live, Own};
use crate::question::Asks;
use crate::ssh_server::rules::{self, Block};
use crate::tailscale::{self, State};
use crate::{device, media, root, sharing, software, ssh_server, words};

pub const SSH_KEYS: &str = "sharing.ssh-keys";
const TERMINAL: &str = "solanum-terminal";
const CASTER: &str = "gnome-network-displays";
const RECEIVER: &str = "uxplay";
const PKEXEC: &str = "pkexec";
const TAILSCALE: &str = "/usr/bin/tailscale";
const MOST: u64 = 1 << 20;

const fn row(
    name: &'static str,
    here: fn() -> bool,
    get: fn() -> Result<String, String>,
    set: fn(&str) -> Result<(), String>,
) -> Own {
    Own {
        name,
        here,
        get,
        set,
        choices: None,
    }
}

fn nothing() -> Result<String, String> {
    Ok(String::new())
}

pub const ROWS: &[Own] = &[
    row("sharing.printers", sharing::here, sharing::printers, |on| {
        root::run(sharing::PRINTERS, &[on])
    }),
    row("sharing.ssh", ssh_server::here, ssh_server::now, |on| {
        root::run(ssh_server::VERB, &[on])
    }),
    row(SSH_KEYS, ssh_server::here, ssh_server::accepted, |what| {
        root::run(ssh_server::VERB, &[what])
    }),
    row("sharing.media", media::here, media::now, media::set),
    row(
        "sharing.folders-add",
        || software::offers(Path::new(folders::PROGRAM).exists()),
        nothing,
        |_| software::open("packages", "samba"),
    ),
    row(
        "sharing.media-add",
        || software::offers(media::here()),
        nothing,
        |_| software::open("packages", "rygel"),
    ),
    row(
        "sharing.cast-add",
        || software::offers(on_path(CASTER)),
        nothing,
        |_| software::open("apps", "networkdisplays"),
    ),
    row(
        "sharing.receive-add",
        || software::offers(on_path(RECEIVER)),
        nothing,
        |_| software::open("apps", RECEIVER),
    ),
    row(
        "sharing.tailscale-add",
        || software::offers(on_path(tailscale::PROGRAM)),
        nothing,
        |_| software::open("apps", tailscale::PROGRAM),
    ),
];

pub const LISTS: &[Live] = &[
    Live {
        name: "sharing.folders",
        here: || Path::new(folders::PROGRAM).exists(),
        read: shared,
        inside: None,
        act: folders_act,
    },
    Live {
        name: "sharing.ssh-still",
        here: ssh_server::here,
        read: still_let_in,
        inside: None,
        act: |_| Ok(()),
    },
    Live {
        name: "sharing.tailscale",
        here: || on_path(tailscale::PROGRAM),
        read: || Ok(vec![tailnet(&tailscale::now()?)]),
        inside: None,
        act: tailscale_act,
    },
];

fn login() -> String {
    std::env::var("USER").unwrap_or_default()
}

fn shared() -> Result<Vec<Item>, String> {
    let text = fs::read_text(Path::new(folders::CONF), MOST).unwrap_or_default();
    let (me, computer) = (login(), device::name().unwrap_or_default());
    let item = |share: &Share| {
        let place = words::home(Path::new(&share.path));
        let address = format!("smb://{computer}/{}", share.name.replace(' ', "%20"));
        let value = match share.write {
            true => t("Others can change it", &[]),
            false => t("Others can look", &[]),
        };
        let item = Item::new(&share.name, &share.name).value(&value);
        if share.owner != me {
            return item.detail(&t("%s's, at %s", &[&share.owner, &address]));
        }
        let question = t("Stop sharing %s? The folder stays.", &[&share.name]);
        let stop = Action::new(folders::REMOVE, &t("Stop sharing", &[])).sure(&question);
        item.detail(&t("%s, at %s", &[&place, &address])).does(stop)
    };
    Ok(shares_in(&text).iter().map(item).collect())
}

pub fn take_keys(what: &str, talk: &Talk) -> Result<(), String> {
    root::steps(ssh_server::VERB, &[what], talk)
}

fn still_let_in() -> Result<Vec<Item>, String> {
    if ssh_server::accepted()? != ssh_server::KEYS {
        return Ok(Vec::new());
    }
    let item = |block: &Block| {
        let place = t("%s, line %d", &[&block.file, &block.line]);
        let mut item = Item::new(&place, &format!("Match {}", block.words)).detail(&place);
        item.mark = Some(Status::Warn);
        item
    };
    Ok(rules::blocks(Path::new("/")).iter().map(item).collect())
}

fn skipped(call: &Call) -> Result<(), String> {
    (call.talk.say)(Event::new(Kind::Skip, &t("Nothing changed", &[])));
    Ok(())
}

fn share(call: &Call) -> Result<(), String> {
    let path = words::unfolded(call.text.trim());
    let usual = Path::new(&path).file_name().unwrap_or_default();
    let mut question = t("The name others see", &[]);
    let mut suggested = folders::suggested(&usual.to_string_lossy());
    let name = loop {
        let Some(name) = call.ask(Asks::Text, &question, &[&suggested]) else {
            return skipped(call);
        };
        let Err(why) = folders::name_ok(&name) else {
            break name;
        };
        question = t("%s\nType another", &[&why]);
        suggested = folders::suggested(&name);
    };
    let question = t("May others change what's in %s?", &[&name]);
    let hows = [("read", "No, they can look"), (folders::WRITE, "Yes")];
    let Some(how) = call.pick(&question, &hows) else {
        return skipped(call);
    };
    root::steps(folders::VERB, &[folders::ADD, &name, &path, how], call.talk)
}

fn folders_act(call: &Call) -> Result<(), String> {
    match call.action {
        folders::ADD => share(call),
        folders::REMOVE => root::run(folders::VERB, &[folders::REMOVE, call.item]),
        _ => root::steps(folders::VERB, &[folders::PASSWORD], call.talk),
    }
}

fn tailnet(now: &tailscale::Tailscale) -> Item {
    let place = [now.name.as_str(), now.address.as_str()];
    let place: Vec<&str> = place.into_iter().filter(|word| !word.is_empty()).collect();
    let label = t("This computer", &[]);
    let (value, action) = match now.state {
        State::On => ("Connected", Some(("down", "Disconnect"))),
        State::Off => ("Disconnected", Some(("up", "Connect"))),
        State::LoggedOut => ("Not signed in", Some(("login", "Sign in"))),
        State::Starting => ("Connecting", None),
    };
    let item = Item::new("this", &label)
        .detail(&place.join(", "))
        .value(&t(value, &[]));
    match action {
        Some((name, label)) => item.does(Action::new(name, &t(label, &[]))),
        None => item,
    }
}

fn tailscale_act(call: &Call) -> Result<(), String> {
    if call.action == "login" {
        return desktop::start(TERMINAL, &[PKEXEC, TAILSCALE, "up"]);
    }
    let word = if call.action == "up" { "up" } else { "down" };
    job::steps(&json::command(PKEXEC, &[TAILSCALE, word]), call.talk)
}
