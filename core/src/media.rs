use std::path::Path;

use solanum_common::words::t;

use crate::values::{NO, YES};
use crate::{firewall, outside, root, units};

pub const VERB: &str = "media-sharing";
pub const ON: &str = "yes|no";
const PROGRAM: &str = "/usr/bin/rygel";
const UNIT: &str = "solanum-media.service";
const TRUSTED: &str = "media";
const PORTS: &str = "8200/tcp 1900/udp";
const PATIENCE: u64 = 10;

pub fn here() -> bool {
    Path::new(PROGRAM).exists()
}

pub fn turn(on: &str) -> Result<(), String> {
    if on != YES {
        return firewall::trust(TRUSTED, "");
    }
    if firewall::on()? != YES {
        let words =
            "Turn the firewall on first: it's what keeps your files from networks you don't trust";
        return Err(t(words, &[]));
    }
    firewall::trust(TRUSTED, PORTS)
}

fn enabled() -> bool {
    let asked = outside::run_within(PATIENCE, "systemctl", &["--user", "is-enabled", UNIT]);
    asked.is_ok_and(|said| said.text().trim() == "enabled")
}

pub fn now() -> Result<String, String> {
    let on = firewall::trusts(TRUSTED) && enabled();
    Ok(if on { YES } else { NO }.to_string())
}

pub fn set(on: &str) -> Result<(), String> {
    if on != YES {
        units::disable(UNIT)?;
        return root::run(VERB, &[NO]);
    }
    root::run(VERB, &[YES])?;
    units::enable(UNIT).and_then(|()| units::restart(UNIT))
}
