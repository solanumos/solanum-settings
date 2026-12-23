use std::time::{SystemTime, UNIX_EPOCH};

use solanum_common::words::t;

pub const HOUR: i32 = 60;
pub const DAY: i32 = 24 * HOUR;
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

unsafe extern "C" {
    safe fn tzset();
}

pub fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| {
        i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
    })
}

pub fn local(at: i64) -> libc::tm {
    let time: libc::time_t = at;
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    tzset();
    unsafe { libc::localtime_r(&time, &mut parts) };
    parts
}

pub fn minute(at: &libc::tm) -> i32 {
    at.tm_hour * HOUR + at.tm_min
}

pub fn minutes(text: &str) -> Option<i32> {
    let (hours, minutes) = text.split_once(':')?;
    let part = |digits: &str, most: i32| {
        let plain = digits.len() == 2 && digits.bytes().all(|byte| byte.is_ascii_digit());
        let number = plain.then(|| digits.parse::<i32>().ok())?;
        number.filter(|number| *number < most)
    };
    Some(part(hours, 24)? * HOUR + part(minutes, HOUR)?)
}

pub fn shown(minute: i32) -> String {
    format!("{:02}:{:02}", minute / HOUR, minute % HOUR)
}

pub fn inside(minute: i32, start: i32, end: i32) -> bool {
    if start <= end {
        (start..end).contains(&minute)
    } else {
        minute >= start || minute < end
    }
}

pub fn weekday(at: i64) -> String {
    let day = usize::try_from(local(at).tm_wday).unwrap_or(0).min(6);
    t(DAYS[day], &[])
}

fn month(parts: &libc::tm) -> String {
    let month = usize::try_from(parts.tm_mon).unwrap_or(0).min(11);
    t(MONTHS[month], &[])
}

pub fn day(at: i64) -> String {
    let parts = local(at);
    format!(
        "{} {} {}",
        parts.tm_mday,
        month(&parts),
        parts.tm_year + 1900
    )
}

pub fn told(month: &str, day: &str, hour: &str) -> Option<String> {
    let month = MONTHS.iter().find(|name| name.starts_with(month))?;
    let (hour, _) = hour.rsplit_once(':')?;
    let day = format!("{day} {}", t(month, &[]));
    Some(t("%s at %s", &[&day, &hour]))
}

pub fn lately(at: i64) -> String {
    let (parts, today) = (local(at), local(now()));
    if (parts.tm_year, parts.tm_yday) != (today.tm_year, today.tm_yday) {
        return when(at);
    }
    t("today at %s", &[&shown(minute(&parts))])
}

pub fn when(at: i64) -> String {
    let parts = local(at);
    let day = format!("{} {}", parts.tm_mday, month(&parts));
    let hour = format!("{:02}:{:02}", parts.tm_hour, parts.tm_min);
    t("%s at %s", &[&day, &hour])
}
