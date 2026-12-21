use crate::own::Own;
use crate::{root, sharing, ssh_server};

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
        here: ssh_server::here,
        get: ssh_server::now,
        set: |on| root::run(ssh_server::VERB, &[on]),
        choices: None,
    },
    Own {
        name: "sharing.ssh-keys",
        here: ssh_server::here,
        get: ssh_server::accepted,
        set: |what| root::run(ssh_server::VERB, &[what]),
        choices: None,
    },
];
