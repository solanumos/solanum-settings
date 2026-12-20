use solanum_common::words::t;

use crate::here::on_path;
use crate::own::Own;
use crate::words::sentence;
use crate::{login, outside, root};

const SAVER: &str = "solanum-screen-saver";
const RANDOM: &str = "random";

pub const ROWS: &[Own] = &[
    Own {
        name: "lock.login",
        here: login::here,
        get: || Ok(login::who()),
        set: |name| root::run(login::VERB, &[name]),
        choices: Some(people),
    },
    Own {
        name: "lock.effect",
        here: || on_path(SAVER),
        get: || outside::get(&[SAVER.to_string(), "effect".to_string()]),
        set: |effect| outside::run(SAVER, &["effect", effect]).map(drop),
        choices: Some(effects),
    },
];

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
