use std::process::ExitCode;

const USAGE: &str = "usage: solanum-settings";

fn main() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}
