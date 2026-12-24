use solanum_common::config::Conf;
use solanum_common::words::t;

use crate::{language, root};

pub const PACKAGE: &str = "settings";
pub const FILE: &str = "region.conf";
pub const FORMATS: &str = "formats";
pub const DATES: &str = "dates";
pub const SAME: &str = "language";
const TIME: &str = "LC_TIME";
const KEYS: [&str; 7] = [
    "LC_NUMERIC",
    "LC_MONETARY",
    "LC_PAPER",
    "LC_NAME",
    "LC_ADDRESS",
    "LC_TELEPHONE",
    "LC_MEASUREMENT",
];
const WAYS: [(&str, &str, &str); 3] = [
    ("day", "en_GB.UTF-8", "31/12/2026, day first"),
    ("month", "en_US.UTF-8", "12/31/2026, month first"),
    ("year", "en_DK.UTF-8", "2026-12-31, year first"),
];

pub fn lines(formats: &str, dates: &str) -> Vec<(&'static str, String)> {
    let formats = Some(formats).filter(|name| *name != SAME && language::plain(name));
    let way = WAYS.iter().find(|(way, ..)| *way == dates);
    let time = way.map(|(_, name, _)| *name).or(formats);
    let each = formats.iter().flat_map(|name| KEYS.map(|key| (key, *name)));
    let all = each.chain(time.map(|name| (TIME, name)));
    all.map(|(key, name)| (key, name.to_string())).collect()
}

fn conf() -> Conf {
    Conf::load(PACKAGE, FILE)
}

fn kept(key: &str) -> String {
    conf().text(key).unwrap_or(SAME).to_string()
}

pub fn now() -> Vec<(&'static str, String)> {
    lines(&kept(FORMATS), &kept(DATES))
}

pub fn formats() -> Result<String, String> {
    Ok(kept(FORMATS))
}

pub fn dates() -> Result<String, String> {
    Ok(kept(DATES))
}

pub fn told(name: &str) -> String {
    match name {
        SAME => t("As the language has them", &[]),
        name => language::label(name),
    }
}

pub fn formats_choices() -> Vec<(String, String)> {
    let same = (SAME.to_string(), told(SAME));
    std::iter::once(same).chain(language::choices()).collect()
}

fn keep(key: &str, value: &str) -> Result<(), String> {
    conf()
        .set(key, value)
        .map_err(|error| t("%s couldn't be changed: %s", &[&FILE, &error]))
}

pub fn made(name: &str) -> Result<(), String> {
    match language::ready(name) {
        true => Ok(()),
        false => root::run(language::MAKE, &[name]),
    }
}

pub fn set_formats(name: &str) -> Result<(), String> {
    if name != SAME {
        language::allows(name)?;
        made(name)?;
    }
    keep(FORMATS, name)
}

pub fn set_dates(way: &str) -> Result<(), String> {
    if let Some((_, name, _)) = WAYS.iter().find(|(own, ..)| *own == way) {
        made(name)?;
    }
    keep(DATES, way)
}

pub fn dates_choices() -> Vec<(String, String)> {
    let same = (SAME.to_string(), t("As the formats have them", &[]));
    let ways = WAYS.map(|(way, _, words)| (way.to_string(), t(words, &[])));
    std::iter::once(same).chain(ways).collect()
}
