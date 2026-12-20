use std::io;
use std::path::Path;
use std::time::Duration;

use solanum_common::bus::upower::{Battery, Charge, History, Sample, Upower};
use solanum_common::words::t;

use crate::list::{Bar, Item};
use crate::own::Live;
use crate::{buses, clock, power};

const DAEMONS: [&str; 2] = ["/usr/libexec/upowerd", "/usr/lib/upower/upowerd"];
const DAY: u64 = 24 * 60 * 60;
const COLUMNS: u64 = 96;
const POINTS: u32 = 2000;
const GAP: u64 = 4;
pub const LISTS: &[Live] = &[Live {
    name: "power.batteries",
    here: || DAEMONS.iter().any(|daemon| Path::new(daemon).is_file()),
    read: batteries,
    act: |call| Err(t("A battery can't %s", &[&call.action])),
}];

fn long(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => t("%s min", &[&minutes]),
        (hours, 0) => t("%s h", &[&hours]),
        (hours, minutes) => t("%s h %s min", &[&hours, &minutes]),
    }
}

fn doing(battery: &Battery) -> String {
    let time = |time: Option<Duration>, words: &str| time.map(|time| t(words, &[&long(time)]));
    let percent = battery.percent.round();
    let more = match battery.charge {
        Charge::Charging => {
            time(battery.until_full, "charging, full in %s").unwrap_or_else(|| t("charging", &[]))
        }
        Charge::Discharging => {
            time(battery.until_empty, "%s left").unwrap_or_else(|| t("in use", &[]))
        }
        Charge::Full => t("full", &[]),
        Charge::Held => t("held at its limit", &[]),
        Charge::Empty => t("empty", &[]),
        Charge::Unknown => return format!("{percent}%"),
    };
    format!("{percent}%, {more}")
}

fn worn(battery: &Battery) -> Option<String> {
    let health = battery.health?.round();
    let holds = t("holds %s%% of what it did when new", &[&health]);
    Some(match battery.cycles.filter(|cycles| *cycles > 0) {
        Some(cycles) => format!("{holds}, {}", t("after %s charges", &[&cycles])),
        None => holds,
    })
}

fn bars(samples: &[Sample], now: u64, span: u64) -> Vec<Option<Bar>> {
    let wide = span / COLUMNS;
    let start = now.saturating_sub(span);
    let mut before: Option<(u64, f64)> = None;
    let mut bars = Vec::new();
    for column in 0..COLUMNS {
        let (from, to) = (start + column * wide, start + (column + 1) * wide);
        let inside = samples
            .iter()
            .filter(|sample| sample.at >= from && sample.at < to && sample.value > 0.0)
            .last();
        let seen = match (inside, before) {
            (Some(sample), _) => Some((sample.at, sample.value)),
            (None, Some((at, value))) if to.saturating_sub(at) <= GAP * wide => Some((at, value)),
            _ => None,
        };
        bars.push(seen.map(|(_, value)| Bar {
            level: value.round().clamp(0.0, 100.0) as u8,
            charging: before.is_some_and(|(_, last)| value > last),
        }));
        before = seen;
    }
    bars
}

fn batteries() -> Result<Vec<Item>, String> {
    let why = |error: io::Error| buses::why(&error, &t("UPower isn't running", &[]));
    let upower = Upower::new(&buses::system()?);
    let week = power::conf().text("graph") == Some("week");
    let span = if week { 7 * DAY } else { DAY };
    let now = u64::try_from(clock::now()).unwrap_or(0);
    let mut items = Vec::new();
    for battery in upower.batteries().map_err(why)? {
        let samples = upower
            .history(&battery, History::Charge, Duration::from_secs(span), POINTS)
            .unwrap_or_default();
        let model = battery.model.trim();
        let label = match model {
            "" => t("Battery", &[]),
            model => t("Battery %s", &[&model]),
        };
        let detail = [Some(doing(&battery)), worn(&battery)];
        let detail: Vec<String> = detail.into_iter().flatten().collect();
        let mut item = Item::new(&battery.path, &label).detail(&detail.join("; "));
        item.graph = bars(&samples, now, span);
        items.push(item);
    }
    Ok(items)
}
