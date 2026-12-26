use std::path::Path;

use solanum_common::words::t;

use crate::{language, outside};

const START: &str = "hunspell-";
const INSTALLED: &str = "/var/lib/dpkg/info";
const PATIENCE: u64 = 20;
const LONGEST: usize = 3;
const NAMES: [(&str, &str); 4] = [
    ("eo", "Esperanto"),
    ("gug", "Guarani"),
    ("kmr", "Kurdish"),
    ("no", "Norwegian"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dictionary {
    pub package: String,
    pub code: String,
    pub installed: bool,
}

pub fn code(package: &str) -> Option<&str> {
    let code = package.strip_prefix(START)?;
    let first = code.split('-').next().unwrap_or(code);
    let short = (2..=LONGEST).contains(&first.len());
    let plain = code
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    (short && plain && first.bytes().all(|byte| byte.is_ascii_lowercase())).then_some(code)
}

pub fn dictionaries(names: &str, installed: impl Fn(&str) -> bool) -> Vec<Dictionary> {
    let dictionary = |package: &str| {
        Some(Dictionary {
            code: code(package)?.to_string(),
            installed: installed(package),
            package: package.to_string(),
        })
    };
    let names = names.lines().map(str::trim);
    let mut found: Vec<Dictionary> = names.filter_map(dictionary).collect();
    found.sort_by(|one, two| {
        let place = |each: &Dictionary| (!each.installed, each.code.clone());
        place(one).cmp(&place(two))
    });
    found
}

pub fn label(code: &str) -> String {
    let mut parts = code.split('-');
    let short = parts.next().unwrap_or(code);
    let place = parts.next().filter(|place| place.len() == 2);
    let named = place.and_then(|place| {
        let base = format!("{short}_{}", place.to_uppercase());
        language::named(&base).map(|(language, place)| format!("{language} ({place})"))
    });
    let alone = || language::spoken(short);
    let known = || {
        let found = NAMES.into_iter().find(|(code, _)| *code == short);
        found.map(|(_, name)| name.to_string())
    };
    let name = named.or_else(alone).or_else(known);
    name.unwrap_or_else(|| code.to_string())
}

pub fn all() -> Result<Vec<Dictionary>, String> {
    let names = outside::run_within(PATIENCE, "apt-cache", &["pkgnames", START])?.text();
    let here = |package: &str| {
        let list = format!("{package}.list");
        Path::new(INSTALLED).join(list).is_file()
    };
    let found = dictionaries(&names, here);
    match found.is_empty() {
        true => Err(t("apt knows no dictionaries: update its lists first", &[])),
        false => Ok(found),
    }
}
