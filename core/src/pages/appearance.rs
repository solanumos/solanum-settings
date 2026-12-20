use solanum_common::words::t;

use crate::daylight::{self, DARK, LIGHT};
use crate::here::on_path;
use crate::own::Own;
use crate::themes;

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
