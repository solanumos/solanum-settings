use std::path::Path;
use std::time::Duration;

use settings_core::bedtime::Bedtime;
use settings_core::{clock, screen_time};
use solanum_common::log;
use solanum_common::run::Limit;
use solanum_common::sway::{Event, Sway};
use solanum_common::words::t;
use wellbeing::breaks::Breaks;
use wellbeing::counter::{Counter, Days};
use wellbeing::moment::Moment;
use wellbeing::scene::{self, Change};

use crate::idle::SECONDS;
use crate::plan::Plan;
use crate::tell::{self, Once};

pub const LIMIT: &str = "limit";
const UNTIL_LOCKED: &str = "/usr/lib/solanum/until-locked";
const LOCKED: i32 = 1;
const PATIENCE: u64 = 5;
const SAVED: Duration = Duration::from_secs(60);
const IDLE: Duration = Duration::from_secs(SECONDS);

pub struct Watch {
    plan: Plan,
    sway: Sway,
    app: String,
    there: bool,
    shown: bool,
    last: Moment,
    saved: Moment,
    counter: Counter,
    breaks: Breaks,
    in_bed: bool,
    limit: Once,
    night: Once,
}

fn locked() -> bool {
    if !Path::new(UNTIL_LOCKED).exists() {
        return false;
    }
    let output = Limit::secs(PATIENCE).capture(UNTIL_LOCKED, &["true"]);
    output.is_ok_and(|output| output.code == Some(LOCKED))
}

fn in_bed(bedtime: Option<&Bedtime>) -> bool {
    bedtime.is_some_and(|bedtime| bedtime.night(clock::now()).is_some())
}

impl Watch {
    pub fn new(plan: Plan, sway: Sway) -> Watch {
        let at = Moment::now();
        let mut watch = Watch {
            sway,
            app: String::new(),
            there: true,
            shown: false,
            last: at,
            saved: at,
            counter: Counter::new(at),
            breaks: Breaks::every(plan.breaks),
            in_bed: in_bed(plan.bedtime.as_ref()),
            limit: Once::called(LIMIT),
            night: Once::called("bedtime"),
            plan,
        };
        watch.app = watch.front();
        watch.tick();
        watch
    }

    fn front(&mut self) -> String {
        match self.sway.tree() {
            Ok(tree) => scene::front(&tree),
            Err(error) => {
                log::warn(format_args!("Sway doesn't say what's in front: {error}"));
                screen_time::DESKTOP.to_string()
            }
        }
    }

    fn look(&mut self) {
        let lit = self.sway.outputs().map(|outputs| scene::lit(&outputs));
        let lit = lit.unwrap_or_else(|error| {
            log::warn(format_args!(
                "Sway doesn't say which screens are on: {error}"
            ));
            false
        });
        self.shown = lit && !locked();
    }

    fn step(&mut self) {
        let at = Moment::now();
        let gap = at.since(&self.last);
        self.last = at;
        let there = self.there && self.shown;
        if self.plan.counts {
            self.counter.saw(at, &self.app, there);
        }
        if self.breaks.due(&gap, there) {
            let words = "Rest your eyes on something far away, stand up and move for a moment.";
            tell::say(&t("Time for a break", &[]), &t(words, &[]));
        }
    }

    fn save(&mut self, days: Days) {
        if days.is_empty() {
            return;
        }
        self.saved = self.last;
        let folder = screen_time::folder();
        let today = screen_time::date(self.last.wall);
        for (date, day) in days {
            match screen_time::add(&folder, &date, &day) {
                Ok(day) if date == today => self.limited(&date, day.total()),
                Ok(_) => {}
                Err(error) => {
                    log::warn(format_args!("{} stays: {error}", folder.display()));
                    self.counter.back(&date, &day);
                }
            }
        }
    }

    fn limited(&mut self, today: &str, total: u32) {
        let limit = self.plan.limit;
        if limit == 0 || total < limit || !self.limit.first(&format!("{today} {limit}")) {
            return;
        }
        let words = "%s today, and your limit is %s.";
        let [total, limit] = [total, limit].map(screen_time::long);
        let title = t("Today's screen time is used up", &[]);
        tell::say(&title, &t(words, &[&total, &limit]));
    }

    fn bed(&mut self) {
        let Some(bedtime) = &self.plan.bedtime else {
            return;
        };
        let night = bedtime.night(self.last.wall);
        if self.in_bed != night.is_some() {
            self.in_bed = night.is_some();
            if bedtime.warm {
                tell::night_again();
            }
        }
        let hushed = bedtime.hushed(clock::minute(&clock::local(self.last.wall)));
        let from = clock::shown(bedtime.from);
        let words = match bedtime.quiet {
            true => t(
                "It's past %s. Notifications wait until %s.",
                &[&from, &clock::shown(bedtime.to)],
            ),
            false => t("It's past %s.", &[&from]),
        };
        let Some(night) = night.filter(|night| self.there && !self.night.said(night)) else {
            return;
        };
        if !self.looks() {
            self.look();
        }
        if self.shown && self.night.first(&night) {
            tell::say_even_if(hushed, &t("It's bedtime", &[]), &words);
        }
    }

    fn looks(&self) -> bool {
        self.plan.counts || self.plan.breaks > 0
    }

    pub fn tick(&mut self) {
        if self.there && self.looks() {
            self.look();
        }
        self.step();
        let long = self.last.since(&self.saved).awake >= SAVED;
        if self.counter.waiting() && (long || !self.there || !self.shown) {
            let days = self.counter.settled(self.last.awake.saturating_sub(IDLE));
            self.save(days);
        }
        self.bed();
    }

    pub fn saw(&mut self, event: &Event) {
        let app = match scene::change(event) {
            Change::Front(app) => app,
            Change::Look => self.front(),
            Change::Nothing => return,
        };
        if app != self.app {
            self.app = app;
            self.step();
        }
    }

    pub fn left(&mut self) {
        self.there = false;
        self.breaks.gone_for(IDLE);
        self.step();
        self.counter
            .gone_since(self.last.awake.saturating_sub(IDLE));
    }

    pub fn came(&mut self) {
        self.there = true;
        self.tick();
    }

    pub fn end(&mut self) {
        self.step();
        let days = self.counter.taken();
        self.save(days);
    }
}
