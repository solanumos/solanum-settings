use solanum_common::words::t;

use crate::here::on_path;
use crate::own::Own;
use crate::themes;

pub const ROWS: &[Own] = &[Own {
    name: "appearance.theme",
    here: || on_path(themes::PROGRAM),
    get: themes::current,
    set: set_theme,
    choices: Some(themes::all),
}];

fn set_theme(theme: &str) -> Result<(), String> {
    let problem = themes::set(theme)?;
    if problem.is_empty() {
        Ok(())
    } else {
        Err(t("The theme changed, with a problem: %s", &[&problem]))
    }
}
