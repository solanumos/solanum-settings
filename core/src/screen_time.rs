use std::collections::BTreeMap;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::clock;

pub const DESKTOP: &str = "Desktop";
pub const HOURS: usize = 24;
pub const KEPT: i64 = 60;
const APP: &str = "app";
const HOUR: &str = "hour";
const TAG: &str = "CACHEDIR.TAG";
const NO_COPIES: &str = "Signature: 8a477f597d28d172789f06886806bc55\n";
const LONGEST: usize = 200;
const DAY: i64 = 24 * 60 * 60;
const NOON: i32 = 12;
const PRIVATE: u32 = 0o600;
const YOURS: u32 = 0o700;
const MOST: u64 = 4 << 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Day {
    pub apps: BTreeMap<String, u32>,
    pub hours: [u32; HOURS],
}

pub fn folder() -> PathBuf {
    paths::state().join("wellbeing/days")
}

pub fn date(at: i64) -> String {
    let at = clock::local(at);
    let (year, month) = (at.tm_year + 1900, at.tm_mon + 1);
    format!("{year:04}-{month:02}-{:02}", at.tm_mday)
}

pub fn noon(date: &str) -> Option<i64> {
    let digits = |byte: (usize, u8)| match byte.0 {
        4 | 7 => byte.1 == b'-',
        _ => byte.1.is_ascii_digit(),
    };
    if date.len() != 10 || !date.bytes().enumerate().all(digits) {
        return None;
    }
    let number = |from: usize, to: usize| date[from..to].parse::<i32>().ok();
    let mut parts = clock::local(0);
    parts.tm_year = number(0, 4)? - 1900;
    parts.tm_mon = number(5, 7)? - 1;
    parts.tm_mday = number(8, 10)?;
    (parts.tm_hour, parts.tm_min, parts.tm_sec) = (NOON, 0, 0);
    parts.tm_isdst = -1;
    let at = unsafe { libc::mktime(&mut parts) };
    (self::date(at) == date).then_some(at)
}

pub fn named(app: &str) -> String {
    let plain: String = app.chars().filter(|letter| !letter.is_control()).collect();
    match plain.trim() {
        "" => DESKTOP.to_string(),
        app if app.len() > LONGEST => DESKTOP.to_string(),
        app => app.to_string(),
    }
}

impl Day {
    pub fn total(&self) -> u32 {
        self.apps
            .values()
            .fold(0, |total, seconds| total.saturating_add(*seconds))
    }

    pub fn add(&mut self, hour: usize, app: &str, seconds: u32) {
        let own = self.apps.entry(named(app)).or_default();
        *own = own.saturating_add(seconds);
        if let Some(hour) = self.hours.get_mut(hour) {
            *hour = hour.saturating_add(seconds);
        }
    }

    pub fn joined(&mut self, other: &Day) {
        for (app, seconds) in &other.apps {
            let own = self.apps.entry(app.clone()).or_default();
            *own = own.saturating_add(*seconds);
        }
        for (own, more) in self.hours.iter_mut().zip(other.hours) {
            *own = own.saturating_add(more);
        }
    }

    pub fn most_used(&self) -> Vec<(&str, u32)> {
        let apps = self.apps.iter();
        let mut apps: Vec<(&str, u32)> = apps.map(|(app, time)| (app.as_str(), *time)).collect();
        apps.sort_by_key(|(app, seconds)| (std::cmp::Reverse(*seconds), *app));
        apps
    }

    pub fn text(&self) -> String {
        let apps = self.most_used().into_iter();
        let apps = apps.map(|(app, seconds)| format!("{APP}\t{seconds}\t{app}\n"));
        let hours = self.hours.iter().enumerate().filter(|(_, time)| **time > 0);
        let hours = hours.map(|(hour, seconds)| format!("{HOUR}\t{seconds}\t{hour}\n"));
        apps.chain(hours).collect()
    }

    pub fn parsed(text: &str) -> Day {
        let mut day = Day::default();
        for line in text.lines() {
            let fields: Vec<&str> = line.splitn(3, '\t').collect();
            let [kind, seconds, what] = fields[..] else {
                continue;
            };
            let Ok(seconds) = seconds.parse::<u32>() else {
                continue;
            };
            if kind == APP {
                let own = day.apps.entry(named(what)).or_default();
                *own = own.saturating_add(seconds);
            } else if kind == HOUR {
                let hour = what.parse::<usize>().ok().filter(|hour| *hour < HOURS);
                if let Some(hour) = hour {
                    day.hours[hour] = seconds.min(60 * 60);
                }
            }
        }
        day
    }
}

pub fn read(folder: &Path, date: &str) -> Day {
    let text = fs::read_text(&folder.join(date), MOST).unwrap_or_default();
    Day::parsed(&text)
}

pub fn dates(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let names = entries.filter_map(|entry| entry.file_name().into_string().ok());
    let mut dates: Vec<String> = names.filter(|name| noon(name).is_some()).collect();
    dates.sort();
    dates
}

fn forget_old(folder: &Path, today: &str) {
    let dates = dates(folder);
    let last = dates.iter().rfind(|date| *date != today);
    let after = last.and_then(|last| noon(last)).map(|at| at + DAY);
    let Some(now) = noon(today).map(|now| after.map_or(now, |after| now.min(after))) else {
        return;
    };
    let oldest = date(now - KEPT * DAY);
    for date in dates.iter().filter(|date| **date < oldest) {
        let _ = std::fs::remove_file(folder.join(date));
    }
}

pub fn add(folder: &Path, date: &str, more: &Day) -> io::Result<Day> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true).mode(YOURS).create(folder)?;
    let (path, tag) = (folder.join(date), folder.join(TAG));
    if !tag.exists() {
        fs::install(&tag, NO_COPIES.as_bytes(), PRIVATE)?;
    }
    if !path.exists() {
        forget_old(folder, date);
    }
    let mut day = match fs::read_text(&path, MOST) {
        Ok(text) => Day::parsed(&text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Day::default(),
        Err(error) => return Err(error),
    };
    day.joined(more);
    fs::install(&path, day.text().as_bytes(), PRIVATE)?;
    Ok(day)
}

pub fn forget() -> Result<(), String> {
    let folder = folder();
    match std::fs::remove_dir_all(&folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(t("%s stays: %s", &[&folder.display(), &error]))
        }
        _ => Ok(()),
    }
}

pub fn last_days(today: &str, many: i64) -> Vec<String> {
    let Some(noon) = noon(today) else {
        return Vec::new();
    };
    (0..many)
        .rev()
        .map(|back| date(noon - back * DAY))
        .collect()
}

pub fn long(seconds: u32) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) if seconds > 0 => t("under a minute", &[]),
        (0, minutes) => t("%s min", &[&minutes]),
        (hours, 0) => t("%s h", &[&hours]),
        (hours, minutes) => t("%s h %s min", &[&hours, &minutes]),
    }
}
