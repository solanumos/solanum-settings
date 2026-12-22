use crate::desktop;
use crate::here::on_path;

pub const PROGRAM: &str = "solanum-software";

pub fn offers(there: bool) -> bool {
    !there && on_path(PROGRAM)
}

pub fn open(page: &str, thing: &str) -> Result<(), String> {
    desktop::start(PROGRAM, &["open", page, thing])
}
