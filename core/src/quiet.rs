use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use solanum_common::config::Conf;
use solanum_common::words::t;
use solanum_common::{fs, log, paths};

use crate::bedtime::{self, Bedtime};
use crate::{clock, outside};

const RULE: &str = "do-not-disturb";
const QUIET: [&str; 3] = [RULE, "focus", "sharing"];
const FILE: &str = "quiet.conf";
const SOUND: &str = "/usr/share/sounds/freedesktop/stereo/message.oga";
pub const MUTE: &str = "x-solanum-mute";
const MINUTE: i64 = 60;

fn inside(conf: &Conf, now: i32) -> bool {
    let at = |key: &str| conf.text(key).and_then(clock::minutes);
    let (Some(from), Some(to)) = (at("from"), at("to")) else {
        return false;
    };
    from != to && clock::inside(now, from, to)
}

fn held() -> PathBuf {
    paths::state().join("settings/quiet")
}

fn hold(on: bool) -> Result<(), String> {
    let path = held();
    let changed = |done: std::io::Result<()>| {
        done.map_err(|error| t("%s couldn't be changed: %s", &[&path.display(), &error]))
    };
    if !on {
        outside::set_dunst_rule(RULE, false)?;
        return changed(std::fs::remove_file(&path));
    }
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    changed(folder.and_then(|()| fs::write(&path, b"")))?;
    outside::set_dunst_rule(RULE, true).inspect_err(|_| {
        let _ = std::fs::remove_file(&path);
    })
}

fn begin() -> Result<(), String> {
    if outside::dunst_rule(RULE)? {
        return Ok(());
    }
    hold(true)
}

pub fn follow() {
    let mut last = None;
    loop {
        let conf = Conf::load("settings", FILE);
        let hours = conf.yes("hours").unwrap_or(false);
        let bedtime = Bedtime::in_conf(&bedtime::conf()).filter(|bedtime| bedtime.quiet);
        let now = clock::minute(&clock::local(clock::now()));
        let abed = bedtime.as_ref().is_some_and(|bedtime| bedtime.hushed(now));
        let wanted = abed || (hours && inside(&conf, now));
        if last != Some(wanted) && (wanted || held().exists()) {
            let done = if wanted { begin() } else { hold(false) };
            match done {
                Ok(()) => last = Some(wanted),
                Err(why) => log::warn(format_args!("quiet hours didn't change: {why}")),
            }
        }
        if !hours && bedtime.is_none() {
            return;
        }
        let left = MINUTE - clock::now().rem_euclid(MINUTE);
        thread::sleep(Duration::from_secs(left.unsigned_abs()));
    }
}

pub fn sound() -> Result<(), String> {
    let said = |name: &str| std::env::var(name).unwrap_or_default();
    let urgent = said("DUNST_URGENCY").eq_ignore_ascii_case("critical");
    let quiet = || {
        let rules = outside::dunst_rules().unwrap_or_default();
        QUIET.iter().any(|rule| rules.get(*rule) == Some(&true))
    };
    if said("DUNST_CATEGORY") == MUTE || (!urgent && quiet()) {
        return Ok(());
    }
    outside::run("pw-play", &[SOUND]).map(drop)
}
