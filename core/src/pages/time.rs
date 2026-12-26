use solanum_common::config::Conf;
use solanum_common::words::t;

use crate::own::Own;
use crate::place::{self, FILE, KEY, ZONE};
use crate::{language, network_time, region, root, time_servers};

pub const ROWS: &[Own] = &[
    Own {
        name: "time.place",
        here: || true,
        get: || {
            let conf = Conf::load("desktop", FILE);
            let place = conf.text(KEY).filter(|place| *place != ZONE);
            Ok(place.unwrap_or_default().to_string())
        },
        set: set_place,
        choices: None,
    },
    Own {
        name: "time.network",
        here: network_time::here,
        get: network_time::on,
        set: |on| root::run(network_time::VERB, &[on]),
        choices: None,
    },
    Own {
        name: "time.sync",
        here: network_time::here,
        get: || Ok(String::new()),
        set: |_| root::run(network_time::SYNC, &[]),
        choices: None,
    },
    Own {
        name: "time.dates",
        here: language::here,
        get: region::dates,
        set: region::set_dates,
        choices: Some(region::dates_choices),
    },
    Own {
        name: "time.servers",
        here: network_time::here,
        get: time_servers::servers,
        set: |words| {
            time_servers::servers_ok(words)?;
            root::run(time_servers::VERB, &[words])
        },
        choices: None,
    },
];

pub fn place_ok(place: &str) -> Result<(), String> {
    let words = "This isn't a latitude and a longitude, such as 36.19,44.01";
    match ["", ZONE].contains(&place) || place::read(place).is_some() {
        true => Ok(()),
        false => Err(t(words, &[])),
    }
}

fn set_place(place: &str) -> Result<(), String> {
    place_ok(place)?;
    let place = if place.is_empty() { ZONE } else { place };
    Conf::load("desktop", FILE)
        .set(KEY, place)
        .map_err(|error| t("%s couldn't be changed: %s", &[&FILE, &error]))
}
