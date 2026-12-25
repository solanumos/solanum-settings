use std::path::Path;

use serde_json::Value;
use solanum_common::log;
use solanum_common::words::t;

use crate::here::on_path;
use crate::job::{self, Call};
use crate::json;
use crate::list::{Action, Item};
use crate::own::Live;
use crate::question::Asks;

const PAGE: &str = "phone";
const PHONE: &str = "solanum-phone";
const CONNECT: &str = "/usr/bin/kdeconnect-cli";
const APP: &str = "kdeconnect-app";

pub const LISTS: &[Live] = &[Live {
    name: "phone.phones",
    here: there,
    read: || {
        let found = look()?;
        let phones = found["phones"].as_array().into_iter().flatten();
        Ok(phones.map(phone).collect())
    },
    inside: None,
    act,
}];

fn there() -> bool {
    on_path(PHONE) && Path::new(CONNECT).exists()
}

fn run(args: &[&str]) -> Result<(), String> {
    job::plain(&json::command(PHONE, args), None)
}

fn look() -> Result<Value, String> {
    let found = json::from(PHONE, &["--json"])?;
    if found["running"] == true {
        return Ok(found);
    }
    let words = match on_path(APP) {
        true => "KDE Connect isn't running. Open it below to start it",
        false => "KDE Connect isn't running. `solanum-phone wake` starts it",
    };
    Err(t(words, &[]))
}

pub fn opened(page: &str) {
    if page != PAGE || !there() || look().is_ok() {
        return;
    }
    if let Err(why) = run(&["wake"]) {
        log::warn(why);
    }
}

fn charge(phone: &Value) -> String {
    match (phone["battery"].as_u64(), phone["charging"] == true) {
        (None, _) => t("In reach", &[]),
        (Some(level), true) => t("Battery %s%%, charging", &[&level]),
        (Some(level), false) => t("Battery %s%%", &[&level]),
    }
}

fn yours(item: Item, phone: &Value) -> Item {
    let name = item.label.clone();
    let unpair = Action::new("unpair", &t("Unpair", &[])).sure(&t(
        "Unpair %s? You'd have to pair it again to use it",
        &[&name],
    ));
    if phone["reachable"] != true {
        return item.detail(&t("Out of reach", &[])).does(unpair);
    }
    let mut files = Action::new("send", &t("Send files", &[]));
    files.asks = Some(Asks::Files.question(&t("Files for %s", &[&name]), &[]));
    item.detail(&charge(phone))
        .does(Action::new("ring", &t("Ring", &[])))
        .does(files)
        .does(Action::new("clipboard", &t("Send what you copied", &[])))
        .does(unpair)
}

fn phone(phone: &Value) -> Item {
    let item = Item::new(&json::text(&phone["id"]), &json::text(&phone["name"]));
    let key = json::text(&phone["key"]);
    let same = t("Pair only if it shows the same key: %s", &[&key]);
    if phone["asking"] == true {
        let accept = Action::new("accept", &t("Accept", &[]));
        let refuse = Action::new("cancel", &t("Refuse", &[]));
        let item = item.detail(&same).now(&t("Wants to pair", &[]));
        return item.does(accept).does(refuse);
    }
    if phone["asked"] == true {
        let cancel = Action::new("cancel", &t("Cancel", &[]));
        return item.detail(&same).does(cancel);
    }
    if phone["paired"] == true {
        return yours(item, phone);
    }
    item.detail(&t("Not paired", &[]))
        .does(Action::new("pair", &t("Pair", &[])))
}

fn act(call: &Call) -> Result<(), String> {
    let mut args = vec![call.action, call.item];
    if call.action == "send" {
        args.extend(call.text.lines());
        if args.len() == 2 {
            return Err(t("No file was chosen", &[]));
        }
    }
    run(&args)
}
