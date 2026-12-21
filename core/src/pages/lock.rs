use solanum_common::config::Conf;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::here::on_path;
use crate::list::Item;
use crate::own::{Live, Own};
use crate::values::{NO, YES};
use crate::words::sentence;
use crate::{json, login, outside, root, sealed};

const FILE: &str = "lock.conf";
const SAVER: &str = "solanum-screen-saver";
const RANDOM: &str = "random";
const READER: &str = "solanum-fingerprint";
const FINGER: &str = "finger";

pub const ROWS: &[Own] = &[
    Own {
        name: "lock.login",
        here: login::here,
        get: || Ok(login::who()),
        set: |name| root::run(login::VERB, &[name]),
        choices: Some(people),
    },
    Own {
        name: "lock.finger",
        here: || on_path(READER),
        get: finger,
        set: |on| {
            let done = conf().set(FINGER, on);
            done.map_err(|error| t("%s couldn't be changed: %s", &[&FILE, &error]))
        },
        choices: None,
    },
    Own {
        name: "lock.effect",
        here: || on_path(SAVER),
        get: || outside::get(&[SAVER.to_string(), "effect".to_string()]),
        set: |effect| outside::run(SAVER, &["effect", effect]).map(drop),
        choices: Some(effects),
    },
];

pub const LISTS: &[Live] = &[Live {
    name: "lock.login-disk",
    here: login::here,
    read: || Ok(warning().into_iter().collect()),
    inside: None,
    act: |_| Ok(()),
}];

fn warning() -> Option<Item> {
    if sealed::yours() {
        return None;
    }
    let item = Item::new("disk", &t("This disk isn't encrypted", &[]));
    let (words, mark) = match login::who().as_str() {
        login::NOBODY => (
            "With someone logging in by themselves, whoever has the computer would have their files as soon as it's on",
            Status::NotRun,
        ),
        _ => (
            "Someone logs in with no password, so whoever has the computer has their files as soon as it's on",
            Status::Warn,
        ),
    };
    let mut item = item.detail(&t(words, &[]));
    item.mark = Some(mark);
    Some(item)
}

fn conf() -> Conf {
    Conf::load("lock", FILE)
}

fn finger() -> Result<String, String> {
    let alone = || t("The lock here takes a password alone", &[]);
    let on = conf().yes(FINGER).ok_or_else(alone)?;
    let saved = json::from(READER, &["list", "--json"])?;
    let none = saved["fingers"].as_array().is_none_or(Vec::is_empty);
    match json::text(&saved["why"]) {
        why if none && !why.is_empty() => Err(why),
        _ if none => Err(t("No finger is saved yet", &[])),
        _ => Ok(if on { YES } else { NO }.to_string()),
    }
}

fn people() -> Vec<(String, String)> {
    let mut found = vec![(login::NOBODY.to_string(), t("Nobody", &[]))];
    found.extend(login::people());
    let now = login::who();
    if !found.iter().any(|(name, _)| *name == now) {
        found.push((now.clone(), now));
    }
    found
}

fn effects() -> Vec<(String, String)> {
    let listed = outside::run(SAVER, &["list"]).map(|output| output.text());
    let listed = listed.unwrap_or_default();
    let names = listed.lines().filter_map(|line| line.split('\t').next());
    let pair = |name: &str| {
        let label = match name {
            RANDOM => t("A different one each time", &[]),
            name => sentence(name),
        };
        (name.to_string(), label)
    };
    names.map(pair).collect()
}
