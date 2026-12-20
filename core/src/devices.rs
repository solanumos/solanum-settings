use std::sync::OnceLock;

use solanum_common::sway::{Input, Sway};
use solanum_common::words::t;

use crate::live;

pub const KINDS: [&str; 2] = ["touchpad", TABLET];
pub const TABLET: &str = "tablet_tool";
const POINTER: &str = "pointer";
const STICKS: [&str; 2] = ["trackpoint", "dualpoint stick"];

static STARTED: OnceLock<Option<Vec<Input>>> = OnceLock::new();

fn inputs() -> Option<Vec<Input>> {
    let mut sway = live::in_sway().then(Sway::connect)?.ok()?;
    sway.inputs().ok()
}

fn known() -> Option<&'static [Input]> {
    STARTED.get_or_init(inputs).as_deref()
}

fn stick(input: &Input) -> bool {
    let name = input.name.to_lowercase();
    let named = STICKS.iter().any(|stick| name.contains(stick));
    named && input.input_type == POINTER && !input.identifier.contains('"')
}

pub fn has(kind: &str) -> Option<bool> {
    let is = |input: &Input| input.input_type == kind;
    known().map(|inputs| inputs.iter().any(is))
}

pub fn has_trackpoint() -> bool {
    known().is_some_and(|inputs| inputs.iter().any(stick))
}

pub fn trackpoints() -> Result<Vec<String>, String> {
    let inputs = inputs().ok_or_else(|| t("Sway doesn't say what's plugged in", &[]))?;
    let sticks = inputs.into_iter().filter(stick);
    Ok(sticks.map(|input| input.identifier).collect())
}
