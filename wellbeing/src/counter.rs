use std::collections::BTreeMap;
use std::time::Duration;

use settings_core::clock;
use settings_core::screen_time::{DESKTOP, Day, date};

use crate::moment::{Gap, Moment};

pub const UNSEEN: Duration = Duration::from_secs(90);
const MINUTE: i64 = 60;
const HOUR: usize = 23;

pub type Days = BTreeMap<String, Day>;

#[derive(Clone, Debug)]
struct Stretch {
    end: Duration,
    wall: i64,
    app: String,
    seconds: u32,
}

#[derive(Clone, Debug)]
pub struct Counter {
    last: Moment,
    app: String,
    counts: bool,
    spare: Duration,
    recent: Vec<Stretch>,
    days: Days,
}

fn hour(at: i64) -> usize {
    let hour = clock::local(at).tm_hour;
    usize::try_from(hour).unwrap_or(0).min(HOUR)
}

fn shares(before: &Moment, at: &Moment, gap: &Gap, seconds: u32) -> [(i64, u32); 2] {
    if !gap.steady || gap.asleep.as_secs() > 0 {
        return [(before.wall, seconds), (before.wall, 0)];
    }
    let now = clock::local(at.wall);
    let into = i64::from(now.tm_min) * MINUTE + i64::from(now.tm_sec);
    let after = u32::try_from(into).unwrap_or(0).min(seconds);
    [(at.wall - into - 1, seconds - after), (at.wall, after)]
}

impl Counter {
    pub fn new(at: Moment) -> Counter {
        Counter {
            last: at,
            app: DESKTOP.to_string(),
            counts: false,
            spare: Duration::ZERO,
            recent: Vec::new(),
            days: Days::new(),
        }
    }

    fn passed(&mut self, at: &Moment, counts: bool) {
        let gap = at.since(&self.last);
        if !(self.counts && counts) || gap.awake > UNSEEN {
            self.spare = Duration::ZERO;
            return;
        }
        let whole = gap.awake + self.spare;
        self.spare = Duration::from_nanos(whole.subsec_nanos().into());
        let seconds = u32::try_from(whole.as_secs()).unwrap_or(0);
        let [before, after] = shares(&self.last, at, &gap, seconds);
        let turn = at.awake.saturating_sub(Duration::from_secs(after.1.into()));
        for (end, (wall, seconds)) in [(turn, before), (at.awake, after)] {
            if seconds > 0 {
                self.recent.push(Stretch {
                    end,
                    wall,
                    app: self.app.clone(),
                    seconds,
                });
            }
        }
    }

    pub fn saw(&mut self, at: Moment, app: &str, counts: bool) {
        self.passed(&at, counts);
        self.last = at;
        self.counts = counts;
        if self.app != app {
            self.app = app.to_string();
        }
    }

    pub fn waiting(&self) -> bool {
        !self.days.is_empty() || !self.recent.is_empty()
    }

    pub fn gone_since(&mut self, awake: Duration) {
        for stretch in &mut self.recent {
            let after = stretch.end.saturating_sub(awake).as_secs();
            let after = u32::try_from(after).unwrap_or(u32::MAX);
            stretch.seconds = stretch.seconds.saturating_sub(after);
        }
        self.recent.retain(|stretch| stretch.seconds > 0);
    }

    pub fn settled(&mut self, before: Duration) -> Days {
        let mut days = std::mem::take(&mut self.days);
        self.recent.retain(|stretch| {
            let settled = stretch.end <= before;
            if settled {
                let day = days.entry(date(stretch.wall)).or_default();
                day.add(hour(stretch.wall), &stretch.app, stretch.seconds);
            }
            !settled
        });
        days
    }

    pub fn taken(&mut self) -> Days {
        self.settled(Duration::MAX)
    }

    pub fn back(&mut self, date: &str, day: &Day) {
        self.days.entry(date.to_string()).or_default().joined(day);
    }
}
