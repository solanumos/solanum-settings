use std::sync::OnceLock;

use solanum_common::sway::{Input, Sway};

use crate::live;

pub const KINDS: [&str; 2] = ["touchpad", "tablet_tool"];

static STARTED: OnceLock<Option<Vec<Input>>> = OnceLock::new();

fn inputs() -> Option<Vec<Input>> {
    let mut sway = live::in_sway().then(Sway::connect)?.ok()?;
    sway.inputs().ok()
}

fn known() -> Option<&'static [Input]> {
    STARTED.get_or_init(inputs).as_deref()
}

pub fn has(kind: &str) -> Option<bool> {
    let is = |input: &Input| input.input_type == kind;
    known().map(|inputs| inputs.iter().any(is))
}
