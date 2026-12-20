use solanum_common::words::t;

use crate::own::Own;
use crate::{computer, root, xkb};

const NONE: &str = "none";
const USUAL: &str = "usual";
const ENGLISH: &str = "us";

pub const ROWS: &[Own] = &[
    Own {
        name: "keyboard.layout",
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

type Pair = (String, String);

fn pairs() -> Result<Vec<Pair>, String> {
    let layouts = computer::keyboard("XKBLAYOUT")?;
    let layouts = if layouts.is_empty() {
        ENGLISH
    } else {
        &layouts
    };
    let variants = computer::keyboard("XKBVARIANT")?;
    let mut variants = variants.split(',').map(str::to_string);
    let pair = |layout: &str| (layout.to_string(), variants.next().unwrap_or_default());
    Ok(layouts.split(',').map(pair).collect())
}

fn joined(pairs: &[Pair], part: fn(&Pair) -> &String) -> String {
    let parts: Vec<&str> = pairs.iter().map(|pair| part(pair).as_str()).collect();
    parts.join(",")
}

fn layout(at: usize) -> Result<String, String> {
    let pairs = pairs()?;
    Ok(pairs.get(at).map_or(NONE, |(layout, _)| layout).to_string())
}

fn set_layout(at: usize, layout: &str) -> Result<(), String> {
    let mut pairs = pairs()?;
    let there = pairs.iter().position(|(each, _)| each == layout);
    match there {
        _ if layout == NONE => {
            pairs.remove(at);
        }
        Some(from) => pairs.swap(from, at),
        None if at < pairs.len() => pairs[at] = (layout.to_string(), String::new()),
        None => pairs.push((layout.to_string(), String::new())),
    }
    let (layouts, variants) = (
        joined(&pairs, |pair| &pair.0),
        joined(&pairs, |pair| &pair.1),
    );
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
    root::run("keyboard-variant", &[&joined(&pairs, |pair| &pair.1)])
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
