use solanum_common::run;
use solanum_common::words::t;

use crate::here::on_path;

pub const PROGRAM: &str = "solanum-software";

pub fn offers(there: bool) -> bool {
    !there && on_path(PROGRAM)
}

pub fn open(page: &str, thing: &str) -> Result<(), String> {
    run::detach(PROGRAM, &["open", page, thing])
        .map_err(|error| t("%s didn't start: %s", &[&PROGRAM, &error]))
}
