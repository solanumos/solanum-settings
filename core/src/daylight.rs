use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use solanum_common::config::Conf;
use solanum_common::words::t;
use solanum_common::{fs, log, paths};

use crate::{clock, outside, place, themes};

const FILE: &str = "daylight.conf";
pub const LIGHT: &str = "light";
pub const DARK: &str = "dark";
const FOLLOW: &str = "follow";
const SUN: &str = "sun";
const TIMES: &str = "times";
const MINUTE: i64 = 60;
const AGAIN: i64 = 60 * MINUTE;

pub fn conf() -> Conf {
    Conf::load("settings", FILE)
}

pub fn followed(conf: &Conf) -> bool {
    matches!(conf.text(FOLLOW), Some(SUN | TIMES))
}

pub fn theme(part: &str) -> Result<String, String> {
    let conf = conf();
    let theme = conf.text(part).map(str::to_string);
    theme.ok_or_else(|| t("%s names no theme for %s", &[&FILE, &part]))
}

pub fn set_theme(part: &str, theme: &str) -> Result<(), String> {
    conf()
        .set(part, theme)
        .map_err(|error| t("%s couldn't be changed: %s", &[&FILE, &error]))
}

fn by_the_sun(conf: &Conf) -> bool {
    conf.text(FOLLOW) == Some(SUN)
}

fn sun(conf: &Conf, at: &libc::tm) -> Option<(i32, i32)> {
    let place = place::here().ok().filter(|_| by_the_sun(conf))?;
    Some(place::daylight(place, at))
}

fn wanted(conf: &Conf, at: &libc::tm) -> Option<(&'static str, String)> {
    let set = |key: &str| conf.text(key).and_then(clock::minutes);
    let hours = || Some((set("light-from")?, set("dark-from")?));
    let (start, end) = sun(conf, at).or_else(hours)?;
    let key = match clock::inside(clock::minute(at), start, end) {
        true => LIGHT,
        false => DARK,
    };
    Some((key, conf.text(key)?.to_string()))
}

fn kept() -> PathBuf {
    paths::state().join("settings/daylight")
}

fn switch(now: &str, theme: &str) -> Result<(), String> {
    if themes::current()? != theme {
        let problem = themes::set(theme)?;
        if !problem.is_empty() {
            log::warn(problem);
        }
    }
    let path = kept();
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    folder
        .and_then(|()| fs::write(&path, now.as_bytes()))
        .map_err(|error| t("%s couldn't be changed: %s", &[&path.display(), &error]))
}

fn say(theme: &str, why: &str) {
    log::warn(format_args!("the theme didn't change to {theme}: {why}"));
    let title = t("The theme couldn't change to %s", &[&themes::pretty(theme)]);
    let body = t("%s. It's tried again in an hour.", &[&why]);
    let told = outside::run("notify-send", &["--app-name=Settings", &title, &body]);
    if let Err(why) = told {
        log::warn(why);
    }
}

fn tick(now: &str, theme: &str, failed: &mut Option<(i64, String)>) {
    let kept = fs::read_text(&kept(), 256).unwrap_or_default();
    let at = clock::now();
    let before = failed.take().filter(|(_, what)| what == now);
    if kept == now {
        return;
    }
    if let Some((last, what)) = &before {
        if (*last..*last + AGAIN).contains(&at) {
            *failed = Some((*last, what.clone()));
            return;
        }
    }
    let Err(why) = switch(now, theme) else {
        return;
    };
    if before.is_none() {
        say(theme, &why);
    }
    *failed = Some((at, now.to_string()));
}

pub fn follow() {
    if let (true, Err(why)) = (by_the_sun(&conf()), place::here()) {
        log::warn(format_args!("the sun's times aren't known: {why}"));
    }
    let mut failed = None;
    loop {
        let conf = conf();
        if !followed(&conf) {
            let _ = std::fs::remove_file(kept());
            return;
        }
        if let Some((part, theme)) = wanted(&conf, &clock::local(clock::now())) {
            tick(&format!("{part} {theme}\n"), &theme, &mut failed);
        }
        let left = MINUTE - clock::now().rem_euclid(MINUTE);
        thread::sleep(Duration::from_secs(left.unsigned_abs()));
    }
}
