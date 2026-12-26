use std::path::Path;

use solanum_common::words::t;

use crate::values::{NO, YES};
use crate::{firewall, root, units};

pub const VERB: &str = "media-sharing";
pub const ON: &str = "yes|no";
const PROGRAM: &str = "/usr/bin/rygel";
const UNIT: &str = "solanum-media.service";
const TRUSTED: &str = "media";
const PORTS: &str = "8200/tcp 1900/udp";

pub fn here() -> bool {
    Path::new(PROGRAM).exists()
}

fn guarded() -> Result<(), String> {
    match firewall::on()?.as_str() {
        YES => Ok(()),
        _ => Err(t(
            "Turn the firewall on first: it's what keeps your files from networks you don't trust",
            &[],
        )),
    }
}

pub fn turn(on: &str) -> Result<(), String> {
    if on != YES {
        return firewall::trust(TRUSTED, "");
    }
    guarded()?;
    firewall::trust(TRUSTED, PORTS)
}

pub fn now() -> Result<String, String> {
    let on = firewall::trusts(TRUSTED) && units::enabled(UNIT);
    Ok(if on { YES } else { NO }.to_string())
}

pub fn set(on: &str) -> Result<(), String> {
    if on != YES {
        root::run(VERB, &[NO])?;
        return units::disable(UNIT);
    }
    guarded()?;
    let started = units::enable(UNIT)
        .and_then(|()| units::restart(UNIT))
        .and_then(|()| units::stays_up(UNIT));
    let opened = started.and_then(|()| root::run(VERB, &[YES]));
    opened.map_err(|why| match units::disable(UNIT) {
        Ok(()) => why,
        Err(more) => format!("{why}; {more}"),
    })
}
