use std::path::PathBuf;

use solanum_common::config::Conf;
use solanum_common::paths;

use crate::{clock, screen_time};

pub const PACKAGE: &str = "wellbeing";
pub const FILE: &str = "wellbeing.conf";
const DAY: i64 = 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bedtime {
    pub from: i32,
    pub to: i32,
    pub quiet: bool,
    pub warm: bool,
}

pub fn conf() -> Conf {
    Conf::load(PACKAGE, FILE)
}

pub fn state(name: &str) -> PathBuf {
    paths::state().join(PACKAGE).join(name)
}

impl Bedtime {
    pub fn in_conf(conf: &Conf) -> Option<Bedtime> {
        if conf.yes("bedtime") != Some(true) {
            return None;
        }
        let at = |key: &str| conf.text(key).and_then(clock::minutes);
        let (from, to) = (at("bedtime-from")?, at("bedtime-to")?);
        let on = |key: &str| conf.yes(key).unwrap_or(false);
        (from != to).then(|| Bedtime {
            from,
            to,
            quiet: on("bedtime-quiet"),
            warm: on("bedtime-warm"),
        })
    }

    pub fn night(&self, at: i64) -> Option<String> {
        let minute = clock::minute(&clock::local(at));
        if !clock::inside(minute, self.from, self.to) {
            return None;
        }
        let before_midnight = self.from <= self.to || minute >= self.from;
        let noon = screen_time::noon(&screen_time::date(at))?;
        let since = if before_midnight { noon } else { noon - DAY };
        Some(screen_time::date(since))
    }

    pub fn hushed(&self, minute: i32) -> bool {
        let from = (self.from + 1) % clock::DAY;
        self.quiet && from != self.to && clock::inside(minute, from, self.to)
    }
}

pub fn now() -> Option<Bedtime> {
    let bedtime = Bedtime::in_conf(&conf())?;
    bedtime.night(clock::now()).map(|_| bedtime)
}
