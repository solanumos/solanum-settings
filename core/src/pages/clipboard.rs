use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::here::on_path;
use crate::job::{self, Call};
use crate::json;
use crate::list::{Action, Item};
use crate::outside::why;
use crate::own::Live;

const PROGRAM: &str = "solanum-clipboard";
const HISTORY: &str = "cliphist";
const PATIENCE: u64 = 10;
const MOST: usize = 64 << 20;

pub const LISTS: &[Live] = &[Live {
    name: "clipboard.history",
    here: || on_path(PROGRAM) && on_path(HISTORY),
    read: history,
    inside: None,
    act: |_: &Call| job::plain(&json::command(PROGRAM, &["wipe"]), None),
}];

fn history() -> Result<Vec<Item>, String> {
    let output = Limit::secs(PATIENCE)
        .most(MOST)
        .capture(HISTORY, &["list"])
        .map_err(|error| t("%s didn't run: %s", &[&HISTORY, &error]))?;
    if !output.ok() {
        return Err(why(HISTORY, &output));
    }
    let kept = output.text().lines().count();
    if kept == 0 {
        return Ok(Vec::new());
    }
    let item = Item::new("kept", &t("Things in it", &[]));
    let question = t("Forget everything you copied? It can't be undone", &[]);
    let forget = Action::new("forget", &t("Forget it all", &[])).sure(&question);
    Ok(vec![item.value(&kept.to_string()).does(forget)])
}
