use std::collections::HashMap;

use solanum_common::events::{Event, Kind};
use solanum_common::words::t;

use super::apps::picked;
use crate::entries::Entry;
use crate::here::on_path;
use crate::job::Call;
use crate::list::{Action, Item};
use crate::own::{Live, Own};
use crate::question::Asks;
use crate::spelling::{self, Dictionary};
use crate::typing::{self, ALL, Engine};
use crate::values::YES;
use crate::{language, region, root, software, speaks};

const FONTS: &str = "fonts-noto-cjk";

pub const ROWS: &[Own] = &[
    Own {
        name: "language.language",
        here: language::here,
        get: language::current,
        set: |name| {
            language::allows(name)?;
            root::run(language::VERB, &[name])
        },
        choices: Some(language::choices),
    },
    Own {
        name: "language.formats",
        here: language::here,
        get: region::formats,
        set: region::set_formats,
        choices: Some(region::formats_choices),
    },
];

pub const LISTS: &[Live] = &[
    Live {
        name: "language.apps",
        here: language::here,
        read: || Ok(spoken()),
        inside: None,
        act: speak,
    },
    Live {
        name: "language.typing",
        here: || ALL.iter().any(Engine::installed) || software::offers(false),
        read: || ALL.iter().map(engine).chain(letters().map(Ok)).collect(),
        inside: None,
        act: type_with,
    },
    Live {
        name: "language.spelling",
        here: || on_path("apt-cache"),
        read: || Ok(dictionaries(&spelling::all()?)),
        inside: None,
        act: |call| software::open("packages", call.item),
    },
];

fn adding(item: Item) -> Item {
    match software::offers(false) {
        true => item.does(Action::new("add", &t("Add", &[]))),
        false => item,
    }
}

fn engine(engine: &Engine) -> Result<Item, String> {
    let label = t(engine.label, &[]);
    if engine.installed() {
        return Ok(Item::toggle(engine.id, &label, typing::on(engine)?));
    }
    let words = "It needs %s, from Debian";
    let item = Item::new(engine.id, &label).detail(&t(words, &[&engine.package]));
    Ok(adding(item))
}

fn letters() -> impl Iterator<Item = Item> {
    let mut used = ALL.iter().filter(|engine| engine.installed());
    let missing = used.find(|engine| !engine.has_letters());
    let item = missing.map(|engine| {
        let words = "Without one, %s shows as empty boxes; it's %s, from Debian";
        let label = t("A font for those letters", &[]);
        let detail = t(words, &[&t(engine.label, &[]), &FONTS]);
        adding(Item::new(FONTS, &label).detail(&detail))
    });
    item.into_iter()
}

fn type_with(call: &Call) -> Result<(), String> {
    let engine = ALL.iter().find(|engine| engine.id == call.item);
    match engine {
        Some(engine) if call.action != "add" => typing::turn(engine, call.text == YES),
        Some(engine) => software::open("packages", engine.package),
        None => software::open("packages", FONTS),
    }
}

fn dictionary(each: &Dictionary) -> Item {
    let item = Item::new(&each.package, &spelling::label(&each.code)).detail(&each.package);
    let (value, action) = match each.installed {
        true => ("Installed", "Remove"),
        false => ("", "Add"),
    };
    let item = item.value(&t(value, &[]));
    match software::offers(false) {
        true => item.does(Action::new("open", &t(action, &[]))),
        false => item,
    }
}

fn dictionaries(all: &[Dictionary]) -> Vec<Item> {
    let items: Vec<Item> = all.iter().map(dictionary).collect();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for item in &items {
        *seen.entry(&item.label).or_default() += 1;
    }
    let alone: Vec<bool> = items.iter().map(|item| seen[&*item.label] == 1).collect();
    let quiet = |(item, alone): (Item, bool)| if alone { item.short("") } else { item };
    items.into_iter().zip(alone).map(quiet).collect()
}

fn label(name: &str) -> String {
    let found = language::choices().into_iter().find(|(own, _)| own == name);
    found.map_or_else(|| name.to_string(), |(_, label)| label)
}

fn spoken() -> Vec<Item> {
    let item = |(entry, name): (Entry, String)| {
        let remove = Action::new("remove", &t("Back to yours", &[]));
        let item = Item::new(&entry.id, &entry.name()).value(&label(&name));
        item.does(remove)
    };
    speaks::chosen().into_iter().map(item).collect()
}

fn chosen(call: &Call) -> Option<(String, String)> {
    let question = t("Which app speaks another language?", &[]);
    let app = picked(call, &question, &speaks::others())?;
    let languages = language::choices();
    let words: Vec<&str> = languages.iter().map(|(_, label)| label.as_str()).collect();
    let answer = call.ask(Asks::Sure, &t("Which language?", &[]), &words)?;
    let found = languages.iter().find(|(_, label)| *label == answer);
    found.map(|(name, _)| (app, name.clone()))
}

fn speak(call: &Call) -> Result<(), String> {
    if call.action == "remove" {
        return speaks::remove(call.item);
    }
    match chosen(call) {
        Some((app, name)) => speaks::add(&app, &name),
        None => {
            (call.talk.say)(Event::new(Kind::Skip, &t("Nothing changed", &[])));
            Ok(())
        }
    }
}
