use std::io;
use std::path::PathBuf;
use std::time::Duration;

use solanum_common::bus::profiles::Profiles;
use solanum_common::bus::upower::Upower;
use solanum_common::config::Conf;
use solanum_common::words::t;
use solanum_common::{fs, log, paths, run};

use crate::{buses, outside};

const FILE: &str = "power.conf";
const SAVER: &str = "power-saver";
const PROFILES: [&str; 3] = ["power-saver", "balanced", "performance"];
const SOUNDS: &str = "/usr/share/sounds/freedesktop/stereo";
const MOST: u64 = 1 << 10;
const MINUTE: Duration = Duration::from_secs(60);
const SETTLE: Duration = Duration::from_millis(300);

struct Plan {
    charger: Option<String>,
    battery: Option<String>,
    saver: u64,
    warn: u64,
    sound: bool,
}

#[derive(Default)]
struct Last {
    charger: Option<bool>,
    before: Option<String>,
    warned: bool,
}

pub fn wakes(state: &str, swaps: &str, start: &str, resume: &str) -> bool {
    let on_disk = |line: &str| !line.contains("/zram") && !line.starts_with("Filename");
    let asked = |word: &str| word.starts_with("resume=");
    let found = !matches!(resume.trim(), "" | "0:0");
    let able = state.split_whitespace().any(|word| word == "disk");
    able && found && swaps.lines().any(on_disk) && start.split_whitespace().any(asked)
}

pub fn conf() -> Conf {
    Conf::load("settings", FILE)
}

fn plan() -> Plan {
    let conf = conf();
    let follows = conf.yes("follow").unwrap_or(false);
    let profile = |key| conf.word(key, &PROFILES).filter(|_| follows);
    let level = |key| conf.number(key, 0..=100).unwrap_or(0);
    Plan {
        charger: profile("charger"),
        battery: profile("battery"),
        saver: level("saver-at"),
        warn: level("warn-at"),
        sound: conf.yes("sound").unwrap_or(false),
    }
}

impl Plan {
    fn idle(&self) -> bool {
        let follows = self.charger.is_some() || self.battery.is_some();
        !follows && self.saver == 0 && self.warn == 0 && !self.sound
    }

    fn profile(&self, charger: bool) -> Option<&str> {
        let wanted = if charger {
            &self.charger
        } else {
            &self.battery
        };
        wanted.as_deref()
    }
}

fn set(profiles: &Profiles, wanted: Option<&str>) {
    let Some(wanted) = wanted else {
        return;
    };
    if let Err(error) = profiles.set(wanted) {
        log::warn(format_args!("the power profile stays as it is: {error}"));
    }
}

fn play(charger: bool) {
    let name = if charger {
        "power-plug"
    } else {
        "power-unplug"
    };
    let file = format!("{SOUNDS}/{name}.oga");
    if let Err(error) = run::detach("pw-play", &[&file]) {
        log::warn(format_args!("pw-play didn't start: {error}"));
    }
}

fn warn(percent: u64) {
    let title = t("The battery is at %s%%", &[&percent]);
    let body = t("Plug in the charger, or save your work.", &[]);
    let args = [
        "--app-name=Settings",
        "--urgency=critical",
        title.as_str(),
        body.as_str(),
    ];
    if let Err(why) = outside::run("notify-send", &args) {
        log::warn(why);
    }
}

fn kept() -> PathBuf {
    paths::state().join("settings/power")
}

fn before() -> Option<String> {
    let text = fs::read_text(&kept(), MOST).ok()?;
    Some(text.trim().to_string())
}

fn keep(before: Option<&str>) {
    let path = kept();
    let folder = || path.parent().map_or(Ok(()), std::fs::create_dir_all);
    let done = match before {
        Some(name) => folder().and_then(|()| fs::write(&path, name.as_bytes())),
        None => std::fs::remove_file(&path),
    };
    if let Err(error) = done {
        log::warn(format_args!("{} is as it was: {error}", path.display()));
    }
}

fn turn(plan: &Plan, upower: &Upower, profiles: &Profiles, last: &mut Last) -> io::Result<()> {
    let Some(battery) = upower.display()? else {
        return Ok(());
    };
    let charger = !upower.on_battery()?;
    let percent = battery.percent.round() as u64;
    let before = last.charger.replace(charger);
    let changed = before != Some(charger);
    let low = !charger && percent <= plan.saver;
    if low && last.before.is_none() {
        last.before = Some(profiles.active().unwrap_or_default());
        keep(last.before.as_deref());
        set(profiles, Some(SAVER));
    } else if charger && last.before.is_some() {
        let before = last.before.take().filter(|name| !name.is_empty());
        set(profiles, plan.profile(charger).or(before.as_deref()));
        keep(None);
    } else if changed && !low {
        set(profiles, plan.profile(charger));
    }
    if changed && before.is_some() && plan.sound {
        play(charger);
    }
    if charger {
        last.warned = false;
    } else if percent <= plan.warn && !last.warned {
        last.warned = true;
        warn(percent);
    }
    Ok(())
}

fn upower_here(upower: &Upower) -> io::Result<bool> {
    match upower.display() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        found => found.map(|battery| battery.is_some()),
    }
}

pub fn follow() -> Result<(), String> {
    let plan = plan();
    let mut last = Last {
        before: before(),
        ..Last::default()
    };
    if plan.idle() && last.before.is_none() {
        return Ok(());
    }
    let why = |error: io::Error| buses::why(&error, &t("UPower isn't running", &[]));
    let bus = buses::system()?;
    let (upower, profiles) = (Upower::new(&bus), Profiles::new(&bus));
    if !upower_here(&upower).map_err(why)? {
        return Ok(());
    }
    let mut watch = upower.watch().map_err(why)?;
    loop {
        turn(&plan, &upower, &profiles, &mut last).map_err(why)?;
        if watch.wait(MINUTE).map_err(why)?.is_some() {
            while watch.wait(SETTLE).map_err(why)?.is_some() {}
        }
    }
}
