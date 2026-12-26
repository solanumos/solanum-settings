use std::path::Path;

use solanum_common::config::Conf;
use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::bedtime;
use crate::entries::{self, Entry};
use crate::here::on_path;
use crate::job::{self, Call};
use crate::json;
use crate::list::{Action, Bar, Item};
use crate::own::{Live, Own};
use crate::screen_time::{self, DESKTOP, Day, HOURS, dates, last_days, long, read};
use crate::values::YES;
use crate::{clock, pages::notifications};

pub const TIMER: &str = "/usr/lib/solanum/bar/focus";
pub const COUNTER: &str = "solanum-wellbeing";
const FILE: &str = "focus.conf";
const FOCUS: &str = "focus";
const START: &str = "start";
const STOP: &str = "stop";
const USUAL: u64 = 25;
const REST: u64 = 5;
const MANY: usize = 8;
const WEEK: i64 = 7;
const HOUR: u32 = 60 * 60;
const HOUR_WIDE: usize = 3;
const DAY_WIDE: usize = 12;
const DAY_APART: usize = 2;
const QUARTER: usize = 6;
const SHORT: usize = 3;
const MOST: u64 = 256;

pub const ROWS: &[Own] = &[Own {
    name: "focus.quiet",
    here: || on_path(TIMER) && notifications::here(),
    get: notifications::quiet_in_focus,
    set: notifications::set_quiet_in_focus,
    choices: None,
}];

pub const LISTS: &[Live] = &[
    Live {
        name: "focus.timer",
        here: || on_path(TIMER),
        read: || Ok(vec![timer_item(timer_now().as_ref())]),
        inside: None,
        act: turn,
    },
    Live {
        name: "focus.today",
        here: || on_path(COUNTER),
        read: || Ok(today()),
        inside: None,
        act: |_| Ok(()),
    },
    Live {
        name: "focus.week",
        here: || on_path(COUNTER),
        read: || Ok(week()),
        inside: Some(|_| Ok(days())),
        act: |_| forget(),
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    pub rests: bool,
    pub ends: i64,
    pub left: i64,
}

pub fn timer(text: &str, now: i64) -> Option<Timer> {
    let mut words = text.split_whitespace();
    let phase = words.next()?;
    let ends = words.next()?.parse::<i64>().ok()?;
    Some(Timer {
        rests: phase != FOCUS,
        ends,
        left: ends.saturating_sub(now).max(0),
    })
}

fn timer_now() -> Option<Timer> {
    let text = fs::read_text(&paths::state().join(FOCUS), MOST).ok()?;
    timer(&text, clock::now())
}

fn minutes() -> u64 {
    let conf = Conf::load("settings", FILE);
    conf.number("minutes", 1..=999).unwrap_or(USUAL)
}

fn rest() -> u64 {
    let conf = Conf::load("bar", FILE);
    conf.number("break", 1..=99).unwrap_or(REST)
}

fn timer_item(timer: Option<&Timer>) -> Item {
    let item = Item::new("timer", &t("Now", &[]));
    let start = |label: &str| Action::new(START, &t(label, &[]));
    let stop = Action::new(STOP, &t("Stop", &[]));
    let Some(timer) = timer else {
        let words = "%d minutes, then a %d-minute break";
        let item = item.detail(&t(words, &[&minutes(), &rest()]));
        return item.value(&t("Off", &[])).does(start("Start"));
    };
    let left = t("%d min left", &[&(timer.left + 59).div_euclid(60)]);
    let until = clock::shown(clock::minute(&clock::local(timer.ends)));
    let quiet = notifications::quiet_in_focus().is_ok_and(|on| on == YES);
    let words = match (timer.rests, quiet) {
        (true, _) => "A break, until %s",
        (false, true) => "Until %s; notifications wait for the break",
        (false, false) => "Until %s",
    };
    let item = item.detail(&t(words, &[&until])).value(&left);
    match timer.rests {
        true => item.does(start("Focus again")).does(stop),
        false => item.does(stop).does(start("Start over")),
    }
}

fn turn(call: &Call) -> Result<(), String> {
    let minutes = minutes().to_string();
    let word = match call.action {
        START => minutes.as_str(),
        STOP => STOP,
        other => return Err(t("%s can't %s", &[&call.item, &other])),
    };
    job::plain(&json::command(TIMER, &[word]), None)
}

fn bar(part: u32, whole: u32) -> Option<Bar> {
    let level = u64::from(part) * 100 / u64::from(whole.max(1));
    Some(Bar {
        level: level.min(100) as u8,
        charging: false,
    })
}

pub fn by_hour(hours: &[u32; HOURS], now: usize) -> Vec<Option<Bar>> {
    let columns = |(hour, seconds): (usize, &u32)| {
        let own = bar(*seconds, HOUR).filter(|_| hour <= now);
        [vec![own; HOUR_WIDE], vec![None]].concat()
    };
    hours.iter().enumerate().flat_map(columns).collect()
}

pub fn by_day(totals: &[u32]) -> Vec<Option<Bar>> {
    let most = totals.iter().copied().max().unwrap_or(0);
    let columns = |total: &u32| {
        let own = bar(*total, most);
        [vec![own; DAY_WIDE], vec![None; DAY_APART]].concat()
    };
    totals.iter().flat_map(columns).collect()
}

fn hours() -> Vec<(usize, String)> {
    let hours = (0..HOURS).step_by(QUARTER);
    let tick = |hour: usize| {
        let time = clock::shown(hour as i32 * clock::HOUR).replace(":00", "");
        (hour * (HOUR_WIDE + 1), time)
    };
    hours.map(tick).collect()
}

fn weekdays(days: &[(String, Day)]) -> Vec<(usize, String)> {
    let tick = |(at, (date, _)): (usize, &(String, Day))| {
        let day = clock::weekday(screen_time::noon(date).unwrap_or_default());
        (
            at * (DAY_WIDE + DAY_APART),
            day.chars().take(SHORT).collect(),
        )
    };
    days.iter().enumerate().map(tick).collect()
}

fn label(app: &str, installed: &[Entry]) -> String {
    if app == DESKTOP {
        return t("No window", &[]);
    }
    let same = |name: &str| name.eq_ignore_ascii_case(app);
    let ours = |entry: &&Entry| same(&entry.id) || same(entry.value("StartupWMClass"));
    let found = installed.iter().find(ours);
    found.map_or_else(|| app.to_string(), Entry::name)
}

pub fn against(total: u32, limit: u32) -> String {
    let limited = long(limit);
    match limit.checked_sub(total) {
        _ if limit == 0 => t("With the screen on and unlocked, and you there", &[]),
        Some(left) if left > 0 => t("%s left of today's %s", &[&long(left), &limited]),
        _ => t("Today's %s are used up", &[&limited]),
    }
}

fn apps(day: &Day) -> Vec<Item> {
    let installed = entries::installed();
    let (used, total) = (day.most_used(), day.total());
    let (first, rest) = used.split_at(used.len().min(MANY));
    let item = |(app, seconds): &(&str, u32)| {
        let item = Item::new(&format!("app {app}"), &label(app, &installed));
        item.value(&long(*seconds))
            .share((*seconds).into(), total.into())
    };
    let mut items: Vec<Item> = first.iter().map(item).collect();
    if !rest.is_empty() {
        let seconds = rest.iter().map(|(_, seconds)| seconds).sum();
        let more = Item::new("more", &t("%d more", &[&rest.len()]));
        items.push(
            more.value(&long(seconds))
                .share(seconds.into(), total.into()),
        );
    }
    items
}

fn today() -> Vec<Item> {
    let now = clock::now();
    let conf = bedtime::conf();
    let day = read(&screen_time::folder(), &screen_time::date(now));
    let total = day.total();
    if total == 0 && conf.yes("screen-time") != Some(true) {
        return Vec::new();
    }
    let limit = conf.number("limit", 0..=24 * 60).unwrap_or(0) as u32 * 60;
    let hour = usize::try_from(clock::local(now).tm_hour).unwrap_or(0);
    let mut all = Item::new("today", &t("All of today, hour by hour", &[]))
        .detail(&against(total, limit))
        .value(&long(total));
    all.graph = by_hour(&day.hours, hour);
    all.ticks = hours();
    [vec![all], apps(&day)].concat()
}

fn seven() -> Vec<(String, Day)> {
    let folder = screen_time::folder();
    let days = last_days(&screen_time::date(clock::now()), WEEK).into_iter();
    days.map(|date| (date.clone(), read(&folder, &date)))
        .collect()
}

fn week() -> Vec<Item> {
    if dates(&screen_time::folder()).is_empty() {
        return Vec::new();
    }
    let days = seven();
    let totals: Vec<u32> = days.iter().map(|(_, day)| day.total()).collect();
    let used = totals.iter().filter(|total| **total > 0).count();
    let all: u32 = totals.iter().sum();
    let each = all.checked_div(u32::try_from(used).unwrap_or(0));
    let words = "About %s on each day you used it";
    let mut item = Item::new("week", &t("All seven together", &[]))
        .detail(&t(words, &[&long(each.unwrap_or(0))]))
        .value(&long(all))
        .does(Action::inside(&t("Show", &[])));
    item.graph = by_day(&totals);
    item.ticks = weekdays(&days);
    vec![item]
}

fn days() -> Vec<Item> {
    let installed = entries::installed();
    let days = seven();
    let most = days.iter().map(|(_, day)| day.total()).max().unwrap_or(0);
    let item = |(date, day): &(String, Day)| {
        let at = screen_time::noon(date).unwrap_or_default();
        let named = t("%s, %s", &[&clock::weekday(at), &clock::day(at)]);
        let top = day.most_used();
        let top = top.iter().find(|(app, _)| *app != DESKTOP);
        let mostly = top.map(|(app, _)| t("Mostly %s", &[&label(app, &installed)]));
        Item::new(date, &named)
            .detail(&mostly.unwrap_or_default())
            .value(&long(day.total()))
            .share(day.total().into(), most.into())
    };
    days.iter().rev().map(item).collect()
}

pub fn forget() -> Result<(), String> {
    job::plain(&json::command(COUNTER, &["forget"]), None)
}

pub fn kept() -> bool {
    on_path(COUNTER) && Path::new(&screen_time::folder()).is_dir()
}
