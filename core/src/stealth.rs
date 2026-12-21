use std::io;
use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::lock;
use solanum_common::words::t;

use crate::firewall;
use crate::values::{NO, YES};

pub const VERB: &str = "firewall-stealth";
pub const ON: &str = "yes|no";
pub const HOOK: &str = "/etc/ufw/after.init";
pub const SAMPLE: &str = "/usr/share/ufw/after.init";
pub const OURS: &str = r#"#!/bin/sh
[ "$1" = start ] || exit 0
drop() {
  table=$1
  chain=$2
  shift 2
  "$table" -w 5 -C "$chain" ! -i lo "$@" -j DROP 2>/dev/null ||
    "$table" -w 5 -I "$chain" ! -i lo "$@" -j DROP 2>/dev/null || :
}
drop iptables ufw-before-input -p icmp --icmp-type echo-request
drop ip6tables ufw6-before-input -p icmpv6 --icmpv6-type echo-request
"#;
const RUNS: u32 = 0o755;
const RESTS: u32 = 0o640;
const MOST: u64 = 64 * 1024;

pub fn here() -> bool {
    firewall::here() && Path::new(SAMPLE).exists()
}

pub fn on() -> Result<String, String> {
    let hook = fs::read(Path::new(HOOK), MOST);
    let on = hook.is_ok_and(|hook| hook == OURS.as_bytes());
    Ok(if on { YES } else { NO }.to_string())
}

pub struct Hook<'a> {
    pub root: &'a Path,
    pub reload: &'a dyn Fn() -> Result<(), String>,
}

impl Hook<'_> {
    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    fn write(&self, data: &[u8], mode: u32) -> Result<(), String> {
        fs::install(&self.at(HOOK), data, mode)
            .map_err(|error| t("%s couldn't be changed: %s", &[&HOOK, &error]))
    }

    pub fn turn(&self, on: &str) -> Result<(), String> {
        let failed = |error: io::Error| t("%s couldn't be read: %s", &[&HOOK, &error]);
        let sample = fs::read(&self.at(SAMPLE), MOST).map_err(failed)?;
        let now = match fs::read(&self.at(HOOK), MOST) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => sample.clone(),
            now => now.map_err(failed)?,
        };
        let ours = now == OURS.as_bytes();
        if !ours && now != sample {
            let words = "%s holds rules of your own, so it's left as it is";
            return Err(t(words, &[&HOOK]));
        }
        if ours == (on == YES) {
            return Ok(());
        }
        let (new, old) = match on {
            YES => ((OURS.as_bytes(), RUNS), (sample.as_slice(), RESTS)),
            _ => ((sample.as_slice(), RESTS), (OURS.as_bytes(), RUNS)),
        };
        self.write(new.0, new.1)?;
        (self.reload)().map_err(|why| {
            let back = self.write(old.0, old.1).and_then(|()| (self.reload)());
            match back {
                Ok(()) => why,
                Err(more) => format!("{why}; {more}"),
            }
        })
    }
}

fn reload() -> Result<(), String> {
    match firewall::on()?.as_str() {
        YES => firewall::reload(),
        _ => Ok(()),
    }
}

pub fn turn(on: &str) -> Result<(), String> {
    let _held = lock::changing("settings").map_err(|error| error.to_string())?;
    let hook = Hook {
        root: Path::new("/"),
        reload: &reload,
    };
    hook.turn(on)
}
