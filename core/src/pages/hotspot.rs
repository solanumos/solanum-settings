use solanum_common::words::t;

use crate::here::on_path;
use crate::job::{self, Call, Code};
use crate::json;
use crate::list::Item;
use crate::own::Live;

const HOTSPOT: &str = "solanum-hotspot";

pub const LISTS: &[Live] = &[Live {
    name: "network.hotspot-join",
    here: || on_path(HOTSPOT),
    read: joined,
    inside: None,
    act,
}];

fn joined() -> Result<Vec<Item>, String> {
    let now = json::from(HOTSPOT, &["--json"])?;
    if now["on"] != true {
        return Ok(Vec::new());
    }
    Ok(vec![Item::new("joined", &json::text(&now["words"]))])
}

fn code(call: &Call) -> Result<(), String> {
    let found = json::from(HOTSPOT, &["code", "--json"])?;
    let words = [("Name", "name"), ("Password", "password")];
    let word = |(label, key): (&str, &str)| (t(label, &[]), json::text(&found[key]));
    (call.talk.show)(Code {
        title: t("Join the hotspot", &[]),
        words: words.into_iter().map(word).collect(),
        rows: json::texts(&found["code"]),
    });
    Ok(())
}

fn act(call: &Call) -> Result<(), String> {
    match call.action {
        "code" => code(call),
        _ => job::plain(&json::command(HOTSPOT, &["password", "-"]), Some(call.text)),
    }
}
