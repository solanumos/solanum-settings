use std::process::ExitCode;

use solanum_common::privilege::Helper;

fn main() -> ExitCode {
    Helper::new("settings").serve()
}
