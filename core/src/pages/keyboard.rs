use solanum_common::sway::{Binding, spoken};
use solanum_common::words::t;

use crate::check::one_line;
use crate::chords::{self, Yours};
use crate::english::{ENGLISH, Pair, joined};
use crate::job::Call;
use crate::list::{Action, Item};
use crate::own::{Live, Own};
use crate::question::Asks;
use crate::row::Row;
use crate::{computer, root, sealed, xkb};

const NONE: &str = "none";
const USUAL: &str = "usual";
const LAYOUT: &str = "keyboard.layout";
const SEALED: &str = "What each key types, for everyone and on the login screen. For the disk password too, build the boot image again under Check";

pub const ROWS: &[Own] = &[
    Own {
        name: LAYOUT,
        here: || true,
        get: || layout(0),
        set: |layout| set_layout(0, layout),
        choices: Some(computer::layouts),
    },
    Own {
        name: "keyboard.variant",
        here: || true,
        get: || variant(0),
        set: |variant| set_variant(0, variant),
        choices: Some(|| variants(0)),
    },
    Own {
        name: "keyboard.second",
        here: || true,
        get: || layout(1),
        set: |layout| set_layout(1, layout),
        choices: Some(others),
    },
    Own {
        name: "keyboard.second-variant",
        here: || true,
        get: || variant(1),
        set: |variant| set_variant(1, variant),
        choices: Some(|| variants(1)),
    },
    Own {
        name: "keyboard.switch",
        here: || true,
        get: || xkb::SWITCH.get(),
        set: |keys| xkb::SWITCH.set(keys),
        choices: None,
    },
    Own {
        name: "keyboard.caps",
        here: || true,
        get: || xkb::CAPS_LOCK.get(),
        set: |does| xkb::CAPS_LOCK.set(does),
        choices: None,
    },
    Own {
        name: "keyboard.compose",
        here: || true,
        get: || xkb::COMPOSE.get(),
        set: |key| xkb::COMPOSE.set(key),
        choices: None,
    },
    Own {
        name: "keyboard.third",
        here: || true,
        get: || xkb::THIRD.get(),
        set: |key| xkb::THIRD.set(key),
        choices: None,
    },
    Own {
        name: "keyboard.modifiers",
        here: || true,
        get: || xkb::MODIFIERS.get(),
        set: |order| xkb::MODIFIERS.set(order),
        choices: None,
    },
];

pub const LISTS: &[Live] = &[
    Live {
        name: "keyboard.yours",
        here: chords::here,
        read: || keys(|yours| yours == Some(Yours::Added)),
        inside: None,
        act: act_on_key,
    },
    Live {
        name: "keyboard.keys",
        here: chords::here,
        read: || keys(|yours| yours != Some(Yours::Added)),
        inside: None,
        act: act_on_key,
    },
];

pub fn describe(row: &mut Row) {
    if row.name == LAYOUT && sealed::start() {
        row.help = SEALED.to_string();
    }
}

fn pairs() -> Result<Vec<Pair>, String> {
    let mut pairs = computer::picked()?;
    if let Some((layout, _)) = pairs.first_mut().filter(|(layout, _)| layout.is_empty()) {
        *layout = ENGLISH.to_string();
    }
    Ok(pairs)
}

fn layout(at: usize) -> Result<String, String> {
    let pairs = pairs()?;
    Ok(pairs.get(at).map_or(NONE, |(layout, _)| layout).to_string())
}

fn set_layout(at: usize, layout: &str) -> Result<(), String> {
    let mut pairs = pairs()?;
    let now = pairs.get(at).map_or(NONE, |(each, _)| each);
    if now == layout {
        return Ok(());
    }
    let there = pairs.iter().position(|(each, _)| each == layout);
    match there {
        _ if layout == NONE => {
            pairs.remove(at);
        }
        Some(from) if at < pairs.len() => pairs.swap(from, at),
        None if at < pairs.len() => pairs[at] = (layout.to_string(), String::new()),
        _ => pairs.push((layout.to_string(), String::new())),
    }
    let (layouts, variants) = joined(&pairs);
    root::run(root::KEYBOARD, &[&layouts, &variants])?;
    xkb::settle()
}

fn variant(at: usize) -> Result<String, String> {
    let pairs = pairs()?;
    let variant = pairs.get(at).map_or("", |(_, variant)| variant);
    Ok(if variant.is_empty() { USUAL } else { variant }.to_string())
}

fn set_variant(at: usize, variant: &str) -> Result<(), String> {
    let mut pairs = pairs()?;
    let variant = if variant == USUAL { "" } else { variant };
    let pair = pairs.get_mut(at);
    let pair = pair.ok_or_else(|| t("There's no second layout", &[]))?;
    pair.1 = variant.to_string();
    root::run("keyboard-variant", &[&joined(&pairs).1])
}

fn others() -> Vec<(String, String)> {
    let first = layout(0).unwrap_or_default();
    let mut found = vec![(NONE.to_string(), t("None", &[]))];
    found.extend(computer::layouts());
    found.retain(|(layout, _)| *layout != first);
    found
}

fn variants(at: usize) -> Vec<(String, String)> {
    let mut found = vec![(USUAL.to_string(), t("The usual one", &[]))];
    found.extend(computer::variants(&layout(at).unwrap_or_default()));
    found
}

fn ordered(binding: &Binding) -> (String, u32) {
    let name = binding.name.to_lowercase();
    let words = name.trim_end_matches(|letter: char| letter.is_ascii_digit());
    let number = name[words.len()..].parse();
    (words.to_string(), number.unwrap_or_default())
}

fn short(binding: &Binding, yours: Option<Yours>) -> Option<String> {
    let words = match (yours, binding.locked) {
        (Some(Yours::Added), _) => return None,
        (Some(Yours::Changed), true) => "On the lock screen too, changed by you",
        (Some(Yours::Changed), false) => "Changed by you",
        (None, true) => "On the lock screen too",
        (None, false) => return Some(String::new()),
    };
    Some(t(words, &[]))
}

fn key(binding: &Binding, yours: Option<Yours>) -> Item {
    let Binding { chord, command, .. } = binding;
    let shown = spoken(chord);
    let detail = match yours {
        Some(Yours::Changed) if binding.locked => {
            t("%s, on the lock screen too, changed by you", &[command])
        }
        Some(Yours::Changed) => t("%s, changed by you", &[command]),
        _ if binding.locked => t("%s, on the lock screen too", &[command]),
        _ => command.clone(),
    };
    let item = Item::new(&chords::id(binding), &binding.name);
    let item = Item {
        short: short(binding, yours),
        ..item.value(&shown).detail(&detail)
    };
    let item = item.keywords(&format!("{shown} {chord} {command}"));
    let item = item.does(Action::new("change", &t("Change", &[])));
    match yours {
        Some(Yours::Changed) => item.does(Action::new("undo", &t("Put it back", &[]))),
        Some(Yours::Added) => {
            let question = t(
                "Remove %s from your keys? It can't be undone",
                &[&binding.name],
            );
            item.does(Action::new("undo", &t("Remove", &[])).sure(&question))
        }
        None => item,
    }
}

fn keys(wanted: fn(Option<Yours>) -> bool) -> Result<Vec<Item>, String> {
    let yours = chords::yours()?;
    let mut all = chords::all();
    all.retain(chords::changes);
    all.sort_by_key(ordered);
    let all = all.iter().map(|each| (each, yours(each)));
    let shown = all.filter(|(_, yours)| wanted(*yours));
    Ok(shown.map(|(each, yours)| key(each, yours)).collect())
}

struct Asking<'a> {
    all: &'a [Binding],
    own: Option<&'a Binding>,
    name: &'a str,
}

impl Asking<'_> {
    fn fits(&self, typed: &str) -> Result<String, String> {
        let chord = chords::fits(typed)?;
        match chords::taken(self.all, self.own, &chord) {
            Some(other) => {
                let words = "%s already runs %s. Press other keys";
                Err(t(words, &[&spoken(&chord), &other]))
            }
            None => Ok(chord),
        }
    }

    fn ask(&self, call: &Call) -> Option<String> {
        let title = t("New keys for %s", &[&self.name]);
        let kept = self.own.map(|own| spoken(&own.chord));
        let kept = kept.unwrap_or_default();
        let mut why = String::new();
        loop {
            let typed = call.ask(Asks::Keys, &title, &[&kept, &why])?;
            match self.fits(&typed) {
                Ok(chord) => return Some(chord),
                Err(refused) => why = refused,
            }
        }
    }
}

fn change(call: &Call, all: &[Binding], own: &Binding) -> Result<(), String> {
    let place = chords::place(own)?;
    let asking = Asking {
        all,
        own: Some(own),
        name: &own.name,
    };
    let chord = match call.text {
        "" => asking.ask(call),
        typed => Some(asking.fits(typed)?),
    };
    match chord.filter(|chord| chord != chords::base(&own.chord)) {
        Some(chord) => chords::change(own, &place, &chord),
        None => Ok(()),
    }
}

fn add(call: &Call, all: &[Binding]) -> Result<(), String> {
    let command = call.text.trim();
    if !one_line(command) || command.ends_with('\\') {
        let whole = "What it runs is one whole line, with no \\ at its end";
        return Err(t(whole, &[]));
    }
    let question = t("What it's called, for the sheet of keys", &[]);
    let Some(name) = call.ask(Asks::Text, &question, &[command]) else {
        return Ok(());
    };
    let name = Some(name.trim()).filter(|name| one_line(name));
    let name = name.unwrap_or(command);
    let own = None;
    match (Asking { all, own, name }).ask(call) {
        Some(chord) => chords::add(name, command, &chord),
        None => Ok(()),
    }
}

fn act_on_key(call: &Call) -> Result<(), String> {
    let all = chords::all();
    if call.action == "add" {
        return add(call, &all);
    }
    let own = all.iter().find(|each| chords::id(each) == call.item);
    let own = own.ok_or_else(|| t("%s isn't bound any more", &[&spoken(call.item)]))?;
    match call.action {
        "undo" => chords::undo(&all, own),
        _ => change(call, &all, own),
    }
}
