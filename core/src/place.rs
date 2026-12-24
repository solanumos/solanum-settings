use std::f64::consts::PI;
use std::path::Path;

use solanum_common::config::Conf;
use solanum_common::fs;
use solanum_common::words::t;

use crate::clock::{DAY, HOUR};
use crate::computer::{LOCALTIME, ZONES};

pub const FILE: &str = "place.conf";
pub const KEY: &str = "place";
pub const ZONE: &str = "zone";
const TABLES: [&str; 2] = ["zone1970.tab", "zone.tab"];
const MOST: u64 = 1 << 20;
const NOON: i32 = DAY / 2;
const HORIZON: f64 = 90.833;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
}

fn decimal(text: &str, most: f64) -> Option<f64> {
    let bare = text.strip_prefix('-').unwrap_or(text);
    let plain = bare
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.');
    let value: f64 = text.parse().ok().filter(|_| plain && !bare.is_empty())?;
    (-most..=most).contains(&value).then_some(value)
}

pub fn read(text: &str) -> Option<Place> {
    let (latitude, longitude) = text.split_once(',')?;
    Some(Place {
        latitude: decimal(latitude.trim(), 90.0)?,
        longitude: decimal(longitude.trim(), 180.0)?,
    })
}

fn degrees(text: &str, whole: usize) -> Option<f64> {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => (-1.0, digits),
        None => (1.0, text.strip_prefix('+')?),
    };
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let part = |from: usize, to: usize| digits.get(from..to)?.parse::<f64>().ok();
    let seconds = match digits.len().checked_sub(whole)? {
        2 => 0.0,
        4 => part(whole + 2, whole + 4)?,
        _ => return None,
    };
    let minutes = part(whole, whole + 2)?;
    Some(sign * (part(0, whole)? + minutes / 60.0 + seconds / 3600.0))
}

fn listed(text: &str) -> Option<Place> {
    let middle = 1 + text.get(1..)?.find(['+', '-'])?;
    Some(Place {
        latitude: degrees(&text[..middle], 2)?,
        longitude: degrees(&text[middle..], 3)?,
    })
}

fn city(zone: &str) -> Option<Place> {
    TABLES.iter().find_map(|table| {
        let text = fs::read_text(&Path::new(ZONES).join(table), MOST).ok()?;
        text.lines().find_map(|line| {
            let mut fields = line.split('\t').skip(1);
            let place = fields.next()?;
            (fields.next()? == zone).then(|| listed(place))?
        })
    })
}

fn of_zone() -> Option<Place> {
    let target = std::fs::canonicalize(LOCALTIME).ok()?;
    let target = target.to_str()?;
    city(target.split_once("/zoneinfo/")?.1)
}

pub fn here() -> Result<Place, String> {
    let conf = Conf::load("desktop", FILE);
    let chosen = conf.text(KEY).unwrap_or(ZONE);
    if chosen == ZONE {
        return of_zone().ok_or_else(|| t("The time zone has no main city", &[]));
    }
    read(chosen).ok_or_else(|| t("%s isn't a place", &[&chosen]))
}

pub fn daylight(place: Place, today: &libc::tm) -> (i32, i32) {
    let angle = 2.0 * PI / 365.0 * f64::from(today.tm_yday);
    let equation = 229.18
        * (0.000075 + 0.001868 * angle.cos()
            - 0.032077 * angle.sin()
            - 0.014615 * (2.0 * angle).cos()
            - 0.040849 * (2.0 * angle).sin());
    let tilt = 0.006918 - 0.399912 * angle.cos() + 0.070257 * angle.sin()
        - 0.006758 * (2.0 * angle).cos()
        + 0.000907 * (2.0 * angle).sin()
        - 0.002697 * (3.0 * angle).cos()
        + 0.00148 * (3.0 * angle).sin();
    let latitude = place.latitude.to_radians();
    let cosine =
        HORIZON.to_radians().cos() / (latitude.cos() * tilt.cos()) - latitude.tan() * tilt.tan();
    if cosine >= 1.0 {
        return (NOON, NOON);
    }
    if cosine <= -1.0 {
        return (0, DAY);
    }
    let half = cosine.acos().to_degrees();
    let offset = f64::from(i32::try_from(today.tm_gmtoff).unwrap_or(0)) / f64::from(HOUR);
    let at = |longitude: f64| f64::from(NOON) - 4.0 * longitude - equation + offset;
    let minute = |at: f64| (at.round() as i32).clamp(0, DAY);
    (
        minute(at(place.longitude + half)),
        minute(at(place.longitude - half)),
    )
}
