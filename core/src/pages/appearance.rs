use std::collections::BTreeSet;

use solanum_common::words::t;

use crate::daylight::{self, DARK, LIGHT};
use crate::here::on_path;
use crate::own::Own;
use crate::{outside, themes};

pub const INTERFACE: &str = "org.gnome.desktop.interface";
const USUAL: &str = "usual";
const SIZE: &str = "11";
const APPS: &str = "font-name";
const DOCUMENTS: &str = "document-font-name";
const CODE: &str = "monospace-font-name";

pub const ROWS: &[Own] = &[
    Own {
        name: "appearance.theme",
        here: || on_path(themes::PROGRAM),
        get: themes::current,
        set: set_theme,
        choices: Some(themes::all),
    },
    Own {
        name: "appearance.light",
        here: || on_path(themes::PROGRAM),
        get: || daylight::theme(LIGHT),
        set: |theme| daylight::set_theme(LIGHT, theme),
        choices: Some(themes::all),
    },
    Own {
        name: "appearance.dark",
        here: || on_path(themes::PROGRAM),
        get: || daylight::theme(DARK),
        set: |theme| daylight::set_theme(DARK, theme),
        choices: Some(themes::all),
    },
    Own {
        name: "appearance.font",
        here: fonts,
        get: || font(APPS),
        set: |family| set_font(APPS, family),
        choices: Some(|| families(APPS, ":")),
    },
    Own {
        name: "appearance.document-font",
        here: fonts,
        get: || font(DOCUMENTS),
        set: |family| set_font(DOCUMENTS, family),
        choices: Some(|| families(DOCUMENTS, ":")),
    },
    Own {
        name: "appearance.code-font",
        here: fonts,
        get: || font(CODE),
        set: |family| set_font(CODE, family),
        choices: Some(|| families(CODE, ":spacing=100")),
    },
];

fn set_theme(theme: &str) -> Result<(), String> {
    let problem = themes::set(theme)?;
    if daylight::followed(&daylight::conf()) {
        let part = if themes::dark(theme)? { DARK } else { LIGHT };
        daylight::set_theme(part, theme)?;
    }
    if problem.is_empty() {
        Ok(())
    } else {
        Err(t("The theme changed, with a problem: %s", &[&problem]))
    }
}

fn fonts() -> bool {
    on_path("gsettings") && on_path("fc-list")
}

fn split(font: &str) -> (&str, &str) {
    match font.rsplit_once(' ') {
        Some((family, size)) if size.parse::<f64>().is_ok() => (family, size),
        _ => (font, SIZE),
    }
}

fn font(key: &str) -> Result<String, String> {
    let font = outside::gsettings(INTERFACE, key)?;
    let (family, _) = split(&font);
    let usual = outside::usual(INTERFACE, key)?;
    let same = family == split(&usual).0;
    Ok(if same { USUAL } else { family }.to_string())
}

fn set_font(key: &str, family: &str) -> Result<(), String> {
    if family == USUAL {
        return outside::reset_gsettings(INTERFACE, key);
    }
    let font = outside::gsettings(INTERFACE, key)?;
    let (_, size) = split(&font);
    outside::set_words(INTERFACE, key, &format!("{family} {size}"))
}

pub fn told(family: &str) -> String {
    match family {
        USUAL => t("The usual one", &[]),
        family => family.to_string(),
    }
}

fn families(key: &str, which: &str) -> Vec<(String, String)> {
    let listed = outside::run("fc-list", &["--format", "%{family[0]}\n", which]);
    let listed = listed.map(|output| output.text()).unwrap_or_default();
    let mut names: BTreeSet<&str> = listed.lines().map(str::trim).collect();
    let font = font(key).unwrap_or_default();
    names.insert(&font);
    let names = names.into_iter().filter(|name| !["", USUAL].contains(name));
    let named = names.map(|name| (name.to_string(), name.to_string()));
    let own = outside::usual(INTERFACE, key).unwrap_or_default();
    let label = match split(&own).0 {
        "" => told(USUAL),
        own => t("%s, as usual", &[&own]),
    };
    let usual = (USUAL.to_string(), label);
    std::iter::once(usual).chain(named).collect()
}
