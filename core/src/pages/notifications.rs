use solanum_common::log;
use solanum_common::words::t;

use crate::apps::{self, App};
use crate::dunst::{Entry, Ours, SOUND};
use crate::here::on_path;
use crate::job::Call;
use crate::json;
use crate::list::Item;
use crate::outside;
use crate::own::{Live, Own};
use crate::quiet::MUTE;
use crate::values::{NO, YES};

const DUNST: &str = "dunstctl";
const FULL: &str = "fullscreen";
const PLACE: &str = "top-right";
const SECONDS: &str = "5";
const KINDS: [&str; 2] = ["urgency_low", "urgency_normal"];
const LONGEST: usize = 200;

type Change = &'static [(&'static str, &'static str)];

const MODES: [(&str, &str, Change); 5] = [
    ("show", "Shown", &[]),
    (
        "stay",
        "Until dismissed",
        &[("timeout", "0"), ("override_dbus_timeout", "0")],
    ),
    (
        "through",
        "Also while it's quiet",
        &[("skip_display", "false"), ("fullscreen", "show")],
    ),
    ("silent", "Kept, with no popup", &[("skip_display", "true")]),
    (
        "off",
        "Dropped",
        &[("skip_display", "true"), ("history_ignore", "true")],
    ),
];

pub const ROWS: &[Own] = &[
    Own {
        name: "notifications.urgent",
        here: || on_path(DUNST),
        get: || said("urgent", "enabled", "false", NO),
        set: |on| keep(&["urgent"], "enabled", (on == NO).then_some("false")),
        choices: None,
    },
    Own {
        name: "notifications.full-screen",
        here: || on_path(DUNST),
        get: || said(FULL, "enabled", "true", YES),
        set: full_screen,
        choices: None,
    },
    Own {
        name: "notifications.focus",
        here: || on_path(DUNST) && on_path("/usr/lib/solanum/bar/focus"),
        get: quiet_in_focus,
        set: set_quiet_in_focus,
        choices: None,
    },
    Own {
        name: "notifications.place",
        here: || on_path(DUNST),
        get: || {
            Ok(Ours::read()?
                .get("global", "origin")
                .unwrap_or(PLACE)
                .to_string())
        },
        set: |place| keep(&["global"], "origin", (place != PLACE).then_some(place)),
        choices: None,
    },
    Own {
        name: "notifications.seconds",
        here: || on_path(DUNST),
        get: || {
            Ok(Ours::read()?
                .get(KINDS[1], "timeout")
                .unwrap_or(SECONDS)
                .to_string())
        },
        set: |seconds| keep(&KINDS, "timeout", (seconds != SECONDS).then_some(seconds)),
        choices: None,
    },
    Own {
        name: "notifications.sound",
        here: || on_path(DUNST) && on_path("pw-play"),
        get: || said("sound", "script", SOUND, YES),
        set: |on| keep(&["sound"], "script", (on == YES).then_some(SOUND)),
        choices: None,
    },
];

pub const LISTS: &[Live] = &[
    Live {
        name: "notifications.apps",
        here: || on_path(DUNST),
        read: rules,
        inside: None,
        act: |call: &Call| change(call.item, |rule| rule.mode = mode(call.text)),
    },
    Live {
        name: "notifications.sounds",
        here: || on_path(DUNST) && on_path("pw-play"),
        read: sounds,
        inside: None,
        act: |call: &Call| change(call.item, |rule| rule.muted = call.text == NO),
    },
];

pub fn here() -> bool {
    on_path(DUNST)
}

pub fn quiet_in_focus() -> Result<String, String> {
    said("focus", "skip_display", "false", NO)
}

pub fn set_quiet_in_focus(on: &str) -> Result<(), String> {
    keep(&["focus"], "skip_display", (on == NO).then_some("false"))
}

struct Rule {
    app: String,
    mode: usize,
    muted: bool,
}

fn said(section: &str, key: &str, value: &str, meaning: &str) -> Result<String, String> {
    let same = Ours::read()?.get(section, key) == Some(value);
    let other = if meaning == YES { NO } else { YES };
    Ok(if same { meaning } else { other }.to_string())
}

fn keep(sections: &[&str], key: &str, value: Option<&str>) -> Result<(), String> {
    let mut ours = Ours::read()?;
    for section in sections {
        ours.put(section, key, value);
    }
    ours.save()
}

fn full_screen(on: &str) -> Result<(), String> {
    if let Err(why) = outside::set_dunst_rule(FULL, on == YES) {
        log::warn(why);
    }
    keep(&[FULL], "enabled", (on == YES).then_some("true"))
}

fn mode(name: &str) -> usize {
    MODES
        .iter()
        .position(|(each, ..)| *each == name)
        .unwrap_or(0)
}

impl Rule {
    fn read(app: String, entries: &[Entry]) -> Rule {
        let has = |(key, value): &(&str, &str)| {
            entries
                .iter()
                .any(|(each, kept)| each == key && kept == value)
        };
        let fits = |(_, _, change): &(&str, &str, Change)| change.iter().all(has);
        Rule {
            mode: MODES.iter().rposition(fits).unwrap_or(0),
            muted: has(&("set_category", MUTE)),
            app,
        }
    }

    fn entries(&self) -> Vec<(&str, &str)> {
        let mute = self.muted.then_some(("set_category", MUTE));
        MODES[self.mode].2.iter().copied().chain(mute).collect()
    }

    fn pops_up(&self) -> bool {
        !["silent", "off"].contains(&MODES[self.mode].0)
    }
}

fn sent() -> Vec<String> {
    let printed = json::from(DUNST, &["history"]).unwrap_or_default();
    let notes = printed["data"][0].as_array().into_iter().flatten();
    let apps = notes.map(|note| json::text(&note["appname"]["data"]));
    let mut apps: Vec<String> = apps
        .filter(|app| !app.is_empty() && app.len() <= LONGEST)
        .collect();
    apps.sort();
    apps.dedup();
    apps
}

fn all() -> Result<Vec<Rule>, String> {
    let ours = Ours::read()?;
    let ruled = ours.apps().into_iter();
    let mut rules: Vec<Rule> = ruled
        .map(|(app, entries)| Rule::read(app, entries))
        .collect();
    for app in sent() {
        if !rules.iter().any(|rule| rule.app == app) {
            rules.push(Rule::read(app, &[]));
        }
    }
    Ok(rules)
}

fn items(rules: &[Rule], item: impl Fn(&Rule, &str) -> Item) -> Vec<Item> {
    let known = apps::all();
    let label = |rule: &Rule| {
        let wanted = rule.app.to_lowercase();
        let same = |app: &&App| {
            [&app.id, &app.name]
                .iter()
                .any(|name| name.to_lowercase() == wanted)
        };
        let found = known.iter().find(same);
        found.map_or_else(|| rule.app.clone(), |app| app.name.clone())
    };
    let mut items: Vec<Item> = rules.iter().map(|rule| item(rule, &label(rule))).collect();
    items.sort_by_key(|item| item.label.to_lowercase());
    items
}

fn rules() -> Result<Vec<Item>, String> {
    let choices = || {
        MODES
            .iter()
            .map(|(name, label, _)| (name.to_string(), t(label, &[])))
    };
    Ok(items(&all()?, |rule, label| {
        Item::choice(&rule.app, label, choices().collect(), MODES[rule.mode].0)
    }))
}

fn sounds() -> Result<Vec<Item>, String> {
    if said("sound", "script", SOUND, YES)? == NO {
        return Ok(Vec::new());
    }
    let mut rules = all()?;
    rules.retain(Rule::pops_up);
    Ok(items(&rules, |rule, label| {
        Item::toggle(&rule.app, label, !rule.muted)
    }))
}

fn change(app: &str, change: impl Fn(&mut Rule)) -> Result<(), String> {
    let rule = all()?.into_iter().find(|rule| rule.app == app);
    let mut rule = rule.ok_or_else(|| t("%s hasn't sent any", &[&app]))?;
    change(&mut rule);
    let mut ours = Ours::read()?;
    ours.rule(app, &rule.entries());
    ours.save()
}
