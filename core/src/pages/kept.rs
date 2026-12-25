use std::path::{Path, PathBuf};

use solanum_common::words::t;

use crate::here::on_path;
use crate::job::{self, Call};
use crate::list::{Action, Item};
use crate::own::Live;
use crate::pages::focus;
use crate::walk::{Walk, never, sized};
use crate::{clean, data, json, recent, root, screen_time, usage};

const JOURNAL: &str = "/var/log/journal";
const CLIPBOARD: &str = "solanum-clipboard";
const COPIED: &str = "cliphist/db";
const RECENT: &str = "recent";
const FORGET: &str = "forget";

pub const LISTS: &[Live] = &[Live {
    name: "privacy.kept",
    here: || true,
    read,
    inside: None,
    act,
}];

fn opened() -> PathBuf {
    data::folders(recent::FILE)
        .into_iter()
        .next()
        .unwrap_or_default()
}

fn weight(path: &Path) -> u64 {
    Walk::new(&never, None).size(path)
}

fn kept(id: &str, label: &str, help: &str, question: &str, size: u64) -> Item {
    let item = Item::new(id, &t(label, &[])).detail(&t(help, &[]));
    if size == 0 {
        return item.value(&t("Nothing", &[]));
    }
    let mut action = Action::new(FORGET, &t("Forget", &[])).sure(&t(question, &[]));
    action.steps = true;
    item.value(&sized(size)).does(action)
}

fn files() -> Item {
    let path = opened();
    let many = recent::count(&path);
    let size = if many == 0 { 0 } else { weight(&path) };
    let mut item = kept(
        RECENT,
        "Files you opened",
        "What apps show you as recent",
        "Forget which files you opened? The files stay where they are",
        size,
    );
    if many > 0 {
        item.value = t("%d, %s", &[&many, &sized(size)]);
    }
    item
}

fn read() -> Result<Vec<Item>, String> {
    let mut items = vec![files()];
    if on_path(CLIPBOARD) {
        items.push(kept(
            CLIPBOARD,
            "What you copied",
            "The clipboard's history",
            "Forget everything you copied?",
            weight(&usage::caches().join(COPIED)),
        ));
    }
    if focus::kept() {
        items.push(kept(
            focus::COUNTER,
            "Your screen time",
            "How long you used the screen each day, and with which app",
            "Forget every day's screen time?",
            weight(&screen_time::folder()),
        ));
    }
    if Path::new(JOURNAL).is_dir() {
        let mut item = kept(
            clean::JOURNAL,
            "The system's logs",
            "The last 14 days stay, for when something goes wrong",
            "Forget the logs from more than 14 days ago?",
            clean::journal_size(),
        );
        let whole = clean::files_size(Path::new(JOURNAL));
        if whole > 0 {
            item.value = sized(whole);
        }
        items.push(item);
    }
    Ok(items)
}

fn act(call: &Call) -> Result<(), String> {
    match call.item {
        RECENT => recent::forget(&opened()),
        CLIPBOARD => job::plain(&json::command(CLIPBOARD, &["wipe"]), None),
        focus::COUNTER => focus::forget(),
        clean::JOURNAL => root::steps(clean::VERB, &[clean::JOURNAL], call.talk),
        other => Err(t("%s isn't kept here", &[&other])),
    }
}
