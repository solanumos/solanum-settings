use crate::job::{Call, Talk};
use crate::list::Item;
use crate::pages::{
    about, accounts, appearance, apps, bar, bluetooth, capture, cleaning, clipboard, developer,
    display, drives, focus, hardware, home, hotspot, icons, kept, keyboard, language, lock, mouse,
    network, notifications, people, phone, power, printers, privacy, proxy, sharing, sound,
    startup, storage, swap, time, vpn, wallpaper,
};
use crate::{account, device, firewall, night, region, themes, time_servers};

pub type Options = fn() -> Vec<(String, String)>;
pub type Steps = fn(&str, &Talk) -> Result<(), String>;
pub type Inside = fn(&str) -> Result<Vec<Item>, String>;

pub struct Own {
    pub name: &'static str,
    pub here: fn() -> bool,
    pub get: fn() -> Result<String, String>,
    pub set: fn(&str) -> Result<(), String>,
    pub choices: Option<Options>,
}

pub struct Live {
    pub name: &'static str,
    pub here: fn() -> bool,
    pub read: fn() -> Result<Vec<Item>, String>,
    pub inside: Option<Inside>,
    pub act: fn(&Call) -> Result<(), String>,
}

const ROWS: [&[Own]; 24] = [
    accounts::ROWS,
    appearance::ROWS,
    icons::ROWS,
    wallpaper::ROWS,
    bar::ROWS,
    display::ROWS,
    focus::ROWS,
    sound::ROWS,
    network::ROWS,
    vpn::ROWS,
    proxy::ROWS,
    bluetooth::ROWS,
    power::ROWS,
    printers::ROWS,
    keyboard::ROWS,
    language::ROWS,
    mouse::ROWS,
    lock::ROWS,
    notifications::ROWS,
    privacy::ROWS,
    sharing::ROWS,
    startup::ROWS,
    swap::ROWS,
    time::ROWS,
];
const STEPS: [(&str, Steps); 1] = [(sharing::SSH_KEYS, sharing::take_keys)];
const LISTS: [&[Live]; 30] = [
    accounts::LISTS,
    language::LISTS,
    sharing::LISTS,
    kept::LISTS,
    people::LISTS,
    lock::LISTS,
    home::LISTS,
    wallpaper::LISTS,
    display::LISTS,
    sound::LISTS,
    network::LISTS,
    hotspot::LISTS,
    bluetooth::LISTS,
    phone::LISTS,
    keyboard::LISTS,
    power::LISTS,
    printers::LISTS,
    hardware::LISTS,
    notifications::LISTS,
    clipboard::LISTS,
    capture::LISTS,
    apps::LISTS,
    startup::LISTS,
    storage::LISTS,
    cleaning::LISTS,
    drives::LISTS,
    focus::LISTS,
    swap::LISTS,
    developer::LISTS,
    about::LISTS,
];

pub fn told(name: &str, value: &str) -> Option<String> {
    Some(match name {
        "appearance.theme" | "appearance.light" | "appearance.dark" => themes::named(value),
        "appearance.font" | "appearance.document-font" | "appearance.code-font" => {
            appearance::told(value)
        }
        "appearance.icons" | "appearance.cursor" => icons::told(value),
        "language.language" => crate::language::label(value),
        "language.formats" => region::told(value),
        "lock.effect" => lock::told(value),
        _ => {
            let mut choices = row(name)?.choices?().into_iter();
            choices.find(|(known, _)| known == value)?.1
        }
    })
}

pub fn takes(name: &str, value: &str) -> Result<(), String> {
    match name {
        "accounts.name" => account::name_ok(value),
        "display.night-from" => night::hour_ok(night::FROM, value),
        "display.night-to" => night::hour_ok(night::TO, value),
        "network.proxy-address" => proxy::address_ok(value),
        "network.proxy-file" => proxy::file_ok(value),
        "network.proxy-skip" => proxy::skip_ok(value),
        "privacy.open" => firewall::ports_ok(value),
        "startup.name" => device::name_ok(&value.to_ascii_lowercase()),
        "time.place" => time::place_ok(value),
        "time.servers" => time_servers::servers_ok(value),
        _ => Ok(()),
    }
}

pub fn row(name: &str) -> Option<&'static Own> {
    ROWS.into_iter().flatten().find(|own| own.name == name)
}

pub fn steps(name: &str) -> Option<Steps> {
    let found = STEPS.iter().find(|(own, _)| *own == name);
    found.map(|(_, steps)| *steps)
}

pub fn list(name: &str) -> Option<&'static Live> {
    LISTS.into_iter().flatten().find(|live| live.name == name)
}
