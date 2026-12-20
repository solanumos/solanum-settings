use std::io::{self, ErrorKind};

use solanum_common::bus::Bus;
use solanum_common::words::t;

pub fn system() -> Result<Bus, String> {
    Bus::system().map_err(|error| t("The system bus can't be reached: %s", &[&error]))
}

pub fn why(error: &io::Error, gone: &str) -> String {
    if error.kind() == ErrorKind::NotFound {
        return gone.to_string();
    }
    let said = error.to_string();
    match said.split_once(": ") {
        Some((name, rest)) if name.contains('.') && !name.contains(' ') => rest.to_string(),
        _ => said,
    }
}
