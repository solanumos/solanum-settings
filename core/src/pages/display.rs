use solanum_common::words::t;

use crate::here::on_path;
use crate::job::Call;
use crate::kanshi::{self, Profile};
use crate::lights::Light;
use crate::list::{Action, Item};
use crate::own::{Live, Own};
use crate::values::{NO, YES};
use crate::{lines, live, night};

const SCALES: &str = "sway/output.conf";
const SCALE: &str = "output * scale %s";

pub const ROWS: &[Own] = &[
    Own {
        name: "display.scale",
        here: || true,
        get: || Ok(lines::value(SCALES, SCALE).unwrap_or_else(|| "1".to_string())),
        set: set_scale,
        choices: None,
    },
    Own {
        name: "display.brightness",
        here: || Light::Screen.here(),
        get: || Light::Screen.percent().map(|percent| percent.to_string()),
        set: |percent| shine(Light::Screen, percent),
        choices: None,
    },
    Own {
        name: "display.keyboard-light",
        here: || Light::Keyboard.here(),
        get: || Light::Keyboard.percent().map(|percent| percent.to_string()),
        set: |percent| shine(Light::Keyboard, percent),
        choices: Some(|| Light::Keyboard.steps()),
    },
    Own {
        name: "display.night",
        here: lit,
        get: || Ok(if night::on() { YES } else { NO }.to_string()),
        set: |on| night::switch(on == YES),
        choices: None,
    },
    Own {
        name: "display.night-from",
        here: lit,
        get: || night::hour(night::FROM),
        set: |hour| night::set_hour(night::FROM, hour),
        choices: None,
    },
    Own {
        name: "display.night-to",
        here: lit,
        get: || night::hour(night::TO),
        set: |hour| night::set_hour(night::TO, hour),
        choices: None,
    },
];

pub const LISTS: &[Live] = &[Live {
    name: "display.kept",
    here: || on_path("kanshi"),
    read: arrangements,
    inside: None,
    act: |call: &Call| match call.action {
        "keep" => kanshi::keep(),
        _ => kanshi::forget(call.item),
    },
}];

fn lit() -> bool {
    on_path(night::PROGRAM)
}

fn shine(light: Light, percent: &str) -> Result<(), String> {
    match percent.parse() {
        Ok(percent) => light.set(percent),
        Err(_) => Err(t("%s isn't a number", &[&percent])),
    }
}

fn set_scale(scale: &str) -> Result<(), String> {
    lines::set(SCALES, SCALE, scale)?;
    live::now(&[SCALE.replace("%s", scale)])?;
    let now = kanshi::now().unwrap_or_default();
    let kept = kanshi::kept()?.iter().any(|profile| profile.id() == now);
    if kept { kanshi::keep() } else { Ok(()) }
}

fn short(screen: &str) -> String {
    let words: Vec<&str> = screen.split_whitespace().collect();
    match words.as_slice() {
        [name @ .., _] if name.len() >= 2 => name.join(" "),
        _ => screen.to_string(),
    }
}

fn arrangement(profile: &Profile, now: &str) -> Item {
    let screens: Vec<String> = profile.screens.iter().map(|name| short(name)).collect();
    let label = screens.join(", ");
    let question = t(
        "Forget how %s are arranged? They come back in their usual order",
        &[&label],
    );
    let forget = Action::new("forget", &t("Forget", &[])).sure(&question);
    let item = Item::new(&profile.id(), &label).detail(&profile.sizes.join(", "));
    let item = item.does(forget);
    if profile.id() == now {
        item.now(&t("These screens", &[]))
    } else {
        item
    }
}

fn arrangements() -> Result<Vec<Item>, String> {
    let now = kanshi::now().unwrap_or_default();
    let kept = kanshi::kept()?;
    Ok(kept
        .iter()
        .map(|profile| arrangement(profile, &now))
        .collect())
}
