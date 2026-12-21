use crate::own::Own;
use crate::{debuggers, firewall, root, stealth, sudo_minutes};

pub const ROWS: &[Own] = &[
    Own {
        name: "privacy.firewall",
        here: firewall::here,
        get: firewall::on,
        set: |on| root::run(firewall::VERB, &[on]),
        choices: None,
    },
    Own {
        name: "privacy.open",
        here: firewall::here,
        get: firewall::ports,
        set: |words| {
            firewall::ports_ok(words)?;
            root::run(firewall::OPEN, &[words])
        },
        choices: None,
    },
    Own {
        name: "privacy.stealth",
        here: stealth::here,
        get: stealth::on,
        set: |on| root::run(stealth::VERB, &[on]),
        choices: None,
    },
    Own {
        name: "privacy.sudo",
        here: sudo_minutes::here,
        get: sudo_minutes::now,
        set: |minutes| root::run(sudo_minutes::VERB, &[minutes]),
        choices: Some(sudo_minutes::choices),
    },
    Own {
        name: "privacy.debuggers",
        here: debuggers::here,
        get: debuggers::on,
        set: |on| root::run(debuggers::VERB, &[on]),
        choices: None,
    },
];
