use crate::own::Own;
use crate::{root, sharing};

pub const ROWS: &[Own] = &[
    Own {
        name: "sharing.printers",
        here: sharing::here,
        get: sharing::printers,
        set: |on| root::run(sharing::PRINTERS, &[on]),
        choices: None,
    },
    Own {
        name: "sharing.ssh",
        here: sharing::ssh_here,
        get: sharing::ssh,
        set: |on| root::run(sharing::SSH, &[on]),
        choices: None,
    },
];
