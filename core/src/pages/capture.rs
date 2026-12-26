use std::collections::HashMap;
use std::path::{Path, PathBuf};

use solanum_common::run::Limit;
use solanum_common::status::Status;
use solanum_common::words::t;
use solanum_common::{config, fs, paths};

use crate::desktop;
use crate::here::on_path;
use crate::job::Call;
use crate::list::{Action, Item};
use crate::outside;
use crate::own::Live;
use crate::values::YES;
use crate::words;

const SCRIPTS: [(&str, &str); 4] = [
    ("chi_sim", "Chinese, simplified"),
    ("chi_sim_vert", "Chinese, simplified, in columns"),
    ("chi_tra", "Chinese, traditional"),
    ("chi_tra_vert", "Chinese, traditional, in columns"),
];
const READER: &str = "tesseract";
const PACKAGE: &str = "screenshot";
const FILE: &str = "languages";
const USUAL: &str = "eng";
const PAGES: &str = "osd";
const NAMES: &str = "/usr/share/iso-codes/json/iso_639-3.json";
const MOST: u64 = 8 << 20;
const PATIENCE: u64 = 10;

struct Folder {
    id: &'static str,
    name: &'static str,
    says: &'static str,
    kind: &'static str,
    usual: &'static str,
}

const FOLDERS: [Folder; 2] = [
    Folder {
        id: "screenshots",
        name: "Screenshots",
        says: "The Print key takes one, into %s",
        kind: "PICTURES",
        usual: "Pictures",
    },
    Folder {
        id: "recordings",
        name: "Recordings",
        says: "Super+Print records, without sound, into %s",
        kind: "VIDEOS",
        usual: "Videos",
    },
];

pub const LISTS: &[Live] = &[
    Live {
        name: "capture.folders",
        here: || on_path("solanum-screenshot"),
        read: || Ok(FOLDERS.iter().map(folder).collect()),
        inside: None,
        act: open,
    },
    Live {
        name: "capture.languages",
        here: || on_path("solanum-pick") && on_path(READER),
        read: languages,
        inside: None,
        act: |call| turn(call.item, call.text == YES),
    },
];

fn place(folder: &Folder) -> PathBuf {
    let found = Limit::secs(PATIENCE).capture("xdg-user-dir", &[folder.kind]);
    let found = found.map(|output| output.text()).unwrap_or_default();
    let found = PathBuf::from(found.trim());
    let home = paths::home();
    let base = match found.is_absolute() && found != home {
        true => found,
        false => home.join(folder.usual),
    };
    base.join(folder.name)
}

fn folder(folder: &Folder) -> Item {
    let place = place(folder);
    let says = t(folder.says, &[&words::home(&place)]);
    let item = Item::new(folder.id, &t(folder.name, &[])).detail(&says);
    if place.is_dir() {
        item.does(Action::new("open", &t("Open", &[])))
    } else {
        item.value(&t("Nothing yet", &[]))
    }
}

fn open(call: &Call) -> Result<(), String> {
    let folder = FOLDERS.iter().find(|folder| folder.id == call.item);
    let place = folder.map(place).unwrap_or_default();
    desktop::start("xdg-open", &[&place])
}

fn chosen() -> Vec<String> {
    let file = config::find(PACKAGE, FILE);
    let text = file.and_then(|file| fs::read_text(&file, MOST).ok());
    let text = text.unwrap_or_default();
    let line = text.lines().next().unwrap_or(USUAL);
    let words = line
        .split('+')
        .map(str::trim)
        .filter(|word| !word.is_empty());
    words.map(str::to_string).collect()
}

fn installed() -> Result<Vec<String>, String> {
    let listed = outside::run(READER, &["--list-langs"])?.text();
    let words = listed.lines().skip(1).map(str::trim);
    let words = words.filter(|word| !word.is_empty() && *word != PAGES);
    Ok(words.map(str::to_string).collect())
}

fn names() -> HashMap<String, String> {
    let text = fs::read_text(Path::new(NAMES), MOST).unwrap_or_default();
    let all: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let pair = |entry: &serde_json::Value| {
        let word = |key: &str| entry[key].as_str().map(str::to_string);
        Some((word("alpha_3")?, word("name")?))
    };
    let all = all["639-3"].as_array().into_iter().flatten();
    all.filter_map(pair).collect()
}

fn languages() -> Result<Vec<Item>, String> {
    let (here, chosen, names) = (installed()?, chosen(), names());
    let missing = chosen.iter().filter(|code| !here.contains(code));
    let item = |code: &String| {
        let name = names.get(code.split('_').next().unwrap_or(code));
        let label = match (name, SCRIPTS.iter().find(|(own, _)| own == code)) {
            (_, Some((_, name))) => t(name, &[]),
            (Some(name), _) if code.contains('_') => format!("{name} ({code})"),
            (Some(name), _) => name.clone(),
            (None, _) => code.clone(),
        };
        let mut item = Item::toggle(code, &label, chosen.contains(code));
        if !here.contains(code) {
            item.mark = Some(Status::Fail);
            let words = "Not installed, so no text is read; its package is tesseract-ocr-%s";
            item = item.help(&t(words, &[&code.replace('_', "-")]));
        }
        item
    };
    let mut items: Vec<Item> = here.iter().chain(missing).map(item).collect();
    items.sort_by_key(|item| item.label.to_lowercase());
    Ok(items)
}

fn turn(code: &str, on: bool) -> Result<(), String> {
    let mut codes = chosen();
    codes.retain(|each| each != code);
    if on {
        codes.push(code.to_string());
    }
    if codes.is_empty() {
        return Err(t("One language stays on, or no text is read", &[]));
    }
    let path = paths::yours(PACKAGE).join(FILE);
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    folder
        .and_then(|()| fs::write(&path, format!("{}\n", codes.join("+")).as_bytes()))
        .map_err(|error| t("%s couldn't be changed: %s", &[&path.display(), &error]))
}
