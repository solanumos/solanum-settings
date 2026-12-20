use crate::own::Own;
use crate::{root, sharing};

pub const ROWS: &[Own] = &[Own {
    name: "sharing.printers",
    here: sharing::here,
    get: sharing::printers,
    set: |on| root::run(sharing::PRINTERS, &[on]),
    choices: None,
}];
