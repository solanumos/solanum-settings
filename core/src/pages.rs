pub(crate) mod about;
pub(crate) mod accounts;
pub(crate) mod appearance;
pub(crate) mod apps;
pub(crate) mod bar;
pub(crate) mod bluetooth;
pub(crate) mod capture;
pub mod check;
pub(crate) mod cleaning;
pub(crate) mod clipboard;
pub(crate) mod developer;
pub(crate) mod display;
pub(crate) mod drives;
pub mod focus;
pub(crate) mod hardware;
pub mod home;
pub(crate) mod hotspot;
pub(crate) mod icons;
pub(crate) mod kept;
pub(crate) mod keyboard;
pub(crate) mod known;
pub(crate) mod language;
pub(crate) mod lock;
pub(crate) mod mouse;
pub(crate) mod network;
pub(crate) mod notifications;
pub(crate) mod people;
pub(crate) mod phone;
pub(crate) mod power;
pub(crate) mod printers;
pub(crate) mod privacy;
pub(crate) mod proxy;
pub(crate) mod sharing;
pub(crate) mod sound;
pub(crate) mod startup;
pub(crate) mod storage;
pub(crate) mod swap;
pub(crate) mod time;
pub(crate) mod vpn;
pub(crate) mod wallpaper;

const TABLE: &str = include_str!("../pages.tsv");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub help: &'static str,
    sections: &'static str,
}

pub fn all() -> impl Iterator<Item = Page> {
    TABLE.lines().filter_map(|line| {
        let mut fields = line.split('\t');
        Some(Page {
            id: fields.next()?,
            label: fields.next()?,
            group: fields.next()?,
            help: fields.next()?,
            sections: fields.next().unwrap_or_default(),
        })
    })
}

pub fn find(id: &str) -> Option<Page> {
    all().find(|page| page.id == id)
}

pub fn sections(id: &str) -> Vec<&'static str> {
    let sections = find(id).map_or("", |page| page.sections);
    sections
        .split('|')
        .filter(|name| !name.is_empty())
        .collect()
}
