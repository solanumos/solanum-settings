use std::io;
use std::path::PathBuf;

use settings_core::bedtime::state;
use solanum_common::run::Limit;
use solanum_common::words::t;
use solanum_common::{fs, log};

const NIGHT: &str = "solanum-night.service";
const PATIENCE: u64 = 10;
const MOST: u64 = 256;

fn run(program: &str, args: &[&str]) {
    match Limit::secs(PATIENCE).capture(program, args) {
        Ok(output) if output.ok() => {}
        Ok(output) => log::warn(format_args!("{program} failed: {}", output.errors())),
        Err(error) => log::warn(format_args!("{program} didn't run: {error}")),
    }
}

pub fn say(title: &str, body: &str) {
    say_even_if(false, title, body);
}

pub fn say_even_if(hushed: bool, title: &str, body: &str) {
    let urgency = match hushed {
        true => "--urgency=critical",
        false => "--urgency=normal",
    };
    let args = ["--app-name=Wellbeing", urgency, "--", title, body];
    run("notify-send", &args);
}

pub fn night_again() {
    run("systemctl", &["--user", "restart", NIGHT]);
}

pub fn again(name: &str) -> Result<(), String> {
    let file = state(name);
    match std::fs::remove_file(&file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(t("%s stays: %s", &[&file.display(), &error]))
        }
        _ => Ok(()),
    }
}

pub struct Once {
    file: PathBuf,
    said: String,
}

impl Once {
    pub fn called(name: &str) -> Once {
        let file = state(name);
        let said = fs::read_text(&file, MOST).unwrap_or_default();
        Once {
            file,
            said: said.trim().to_string(),
        }
    }

    pub fn said(&self, what: &str) -> bool {
        self.said == what
    }

    pub fn first(&mut self, what: &str) -> bool {
        if self.said(what) {
            return false;
        }
        self.said = what.to_string();
        let folder = self.file.parent().map_or(Ok(()), std::fs::create_dir_all);
        let kept = folder.and_then(|()| fs::write(&self.file, format!("{what}\n").as_bytes()));
        if let Err(error) = kept {
            log::warn(format_args!("{} stays: {error}", self.file.display()));
        }
        true
    }
}
