use solanum_common::run::Limit;
use solanum_common::words::t;

use super::Look;
use super::pack::About;
use crate::here::on_path;
use crate::pages::home;
use crate::{live, outside, units};

const THEME: &str = "solanum-theme";
const SCHEMA: &str = "org.gnome.desktop.interface";
const KEYS: [&str; 11] = [
    "cursor-size",
    "cursor-theme",
    "document-font-name",
    "font-antialiasing",
    "font-hinting",
    "font-name",
    "font-rgba-order",
    "icon-theme",
    "monospace-font-name",
    "overlay-scrolling",
    "text-scaling-factor",
];
const WATCHERS: [&str; 4] = [
    "solanum-daylight.service",
    "solanum-night.service",
    "solanum-power.service",
    "solanum-quiet.service",
];
const OURS: &str = "settings";
const THEMES: &str = "themes";
const SWITCH: u64 = 180;

fn theme() -> String {
    if !on_path(THEME) {
        return String::new();
    }
    let said = outside::run(THEME, &["current"]);
    said.map(|output| output.text().trim().to_string())
        .unwrap_or_default()
}

pub fn settings() -> Vec<[String; 3]> {
    let listed = outside::run("gsettings", &["list-recursively", SCHEMA]);
    let listed = listed.map(|output| output.text()).unwrap_or_default();
    let each = |line: &str| {
        let mut words = line.splitn(3, ' ').map(str::to_string);
        Some([words.next()?, words.next()?, words.next()?])
    };
    listed.lines().filter_map(each).collect()
}

fn look() -> Look {
    let ours = |[_, key, _]: &[String; 3]| KEYS.contains(&key.as_str());
    let settings = settings().into_iter().filter(ours);
    settings.map(|[_, key, value]| (key, value)).collect()
}

pub fn about() -> About {
    About {
        system: home::system(),
        theme: theme(),
        look: look(),
        ..About::default()
    }
}

pub fn changes_theme(before: &About, wanted: &About) -> bool {
    !wanted.theme.is_empty() && !before.theme.is_empty() && before.theme != wanted.theme
}

fn new_looks<'a>(before: &'a About, wanted: &'a About) -> impl Iterator<Item = (&'a str, &'a str)> {
    let known = wanted.look.iter().filter(|(key, value)| {
        let now = before.look.get(*key);
        now.is_some_and(|now| now != *value) && KEYS.contains(&key.as_str())
    });
    known.map(|(key, value)| (key.as_str(), value.as_str()))
}

pub fn changes(before: &About, wanted: &About) -> bool {
    changes_theme(before, wanted) || new_looks(before, wanted).next().is_some()
}

fn switched(name: &str) -> Result<(), String> {
    let output = Limit::secs(SWITCH)
        .capture(THEME, &["set", name])
        .map_err(|error| t("%s didn't run: %s", &[&THEME, &error]))?;
    match output.ok() {
        true => Ok(()),
        false => Err(outside::why(THEME, &output)),
    }
}

pub fn follow(before: &About, wanted: &About, tools: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    for (key, value) in new_looks(before, wanted) {
        problems.extend(outside::set_gsettings(SCHEMA, key, value).err());
    }
    let named = |tool: &str| tools.iter().any(|each| each == tool);
    let theme = match changes_theme(before, wanted) {
        true => &wanted.theme,
        false => &before.theme,
    };
    let themed = !theme.is_empty() && (named(THEMES) || *theme != before.theme);
    let reloaded = themed.then(|| switched(theme));
    match reloaded {
        Some(Ok(())) => {}
        reloaded => {
            problems.extend(reloaded.and_then(Result::err));
            problems.extend(tools.iter().filter_map(|tool| live::reload(tool).err()));
        }
    }
    if named(OURS) {
        problems.extend(
            WATCHERS
                .iter()
                .filter_map(|unit| units::restart(unit).err()),
        );
    }
    problems
}
