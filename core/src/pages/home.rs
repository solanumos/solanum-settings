use std::collections::HashMap;
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use solanum_common::words::t;
use solanum_common::{fs, log, paths};

use crate::list::{Action, Item, List};
use crate::load::{Settings, load};
use crate::own::Live;
use crate::pages::{self, Page};
use crate::row::Row;
use crate::value::values;

const HOME: &str = "home";
const PAGES: &str = "home.pages";
const SHORTCUTS: &str = "Shortcuts";
const SHOWN: usize = 6;
const USUAL: [&str; SHOWN] = [
    "updates", "restore", "display", "sound", "network", "capture",
];
const HEAVIEST: [&str; 7] = [
    "privacy.firewall",
    "lock.lock",
    "lock.before-sleep",
    "power.warn-at",
    "power.limit",
    "display.night",
    "appearance.follow",
];
const COUNTED: usize = 3;
const PATIENCE: Duration = Duration::from_secs(5);
const MOST: u64 = 1 << 20;
const ROOT: &CStr = c"/";
const DEBIAN: &str = "/etc/debian_version";
const GIB: u64 = 1 << 20;
const UNKNOWN: [&str; 12] = [
    "",
    "default string",
    "invalid",
    "n/a",
    "none",
    "not applicable",
    "not specified",
    "o.e.m.",
    "system product name",
    "system version",
    "to be filled by o.e.m.",
    "unknown",
];

pub const LISTS: &[Live] = &[
    Live {
        name: "home.computer",
        here: || true,
        read: || Ok(facts()),
        inside: None,
        act: |_| Ok(()),
    },
    Live {
        name: "home.tips",
        here: || true,
        read: || Ok(tips(&load().here())),
        inside: None,
        act: |_| Ok(()),
    },
    Live {
        name: PAGES,
        here: || true,
        read: || Ok(most_opened(&load().here())),
        inside: None,
        act: |_| Ok(()),
    },
];

fn read(path: &str) -> String {
    let text = fs::read_text(Path::new(path), MOST).unwrap_or_default();
    text.trim().to_string()
}

pub(super) fn field(text: &str, key: &str, mark: char) -> String {
    let found = text.lines().find_map(|line| {
        let (name, value) = line.split_once(mark)?;
        (name.trim() == key).then(|| value.trim().trim_matches('"').to_string())
    });
    found.unwrap_or_default()
}

pub(super) fn model() -> String {
    let given = |name: &str| {
        let text = read(&format!("/sys/class/dmi/id/{name}"));
        Some(text).filter(|text| !UNKNOWN.contains(&text.to_lowercase().as_str()))
    };
    let maker = given("sys_vendor").unwrap_or_default();
    let version = given("product_version").filter(|_| maker.eq_ignore_ascii_case("lenovo"));
    version
        .or_else(|| given("product_name"))
        .unwrap_or_default()
}

pub(super) fn processor() -> String {
    let name = field(&read("/proc/cpuinfo"), "model name", ':');
    let name = ["(R)", "(TM)", "(tm)"]
        .iter()
        .fold(name, |name, mark| name.replace(mark, ""));
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn memory() -> String {
    let total = field(&read("/proc/meminfo"), "MemTotal", ':');
    let total = total
        .trim_end_matches("kB")
        .trim()
        .parse::<u64>()
        .unwrap_or(0);
    match total.div_ceil(GIB) {
        0 => String::new(),
        size => format!("{size} GB"),
    }
}

fn size(bytes: u64) -> String {
    let gigabytes = bytes as f64 / 1e9;
    if gigabytes >= 1000.0 {
        format!("{:.1} TB", gigabytes / 1000.0)
    } else {
        format!("{gigabytes:.0} GB")
    }
}

fn disk() -> String {
    let mut space: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(ROOT.as_ptr(), &mut space) } != 0 || space.f_blocks == 0 {
        return String::new();
    }
    let bytes = |blocks: u64| size(blocks.saturating_mul(space.f_frsize));
    let (free, whole) = (bytes(space.f_bavail), bytes(space.f_blocks));
    t("%s free of %s", &[&free, &whole])
}

pub(crate) fn system() -> String {
    field(&read("/etc/os-release"), "PRETTY_NAME", '=')
}

fn whole() -> String {
    let (name, debian) = (system(), read(DEBIAN));
    match debian.is_empty() || name.is_empty() || name.starts_with("Debian") {
        true => name,
        false => t("%s, on Debian %s", &[&name, &debian]),
    }
}

fn facts() -> Vec<Item> {
    let facts = [
        ("system", "System", whole()),
        ("name", "Name", read("/proc/sys/kernel/hostname")),
        ("processor", "Processor", processor()),
        ("memory", "Memory", memory()),
        ("disk", "Disk", disk()),
    ];
    let known = facts.into_iter().filter(|(_, _, value)| !value.is_empty());
    known
        .map(|(id, label, value)| Item::new(id, &t(label, &[])).value(&value))
        .collect()
}

fn tips(settings: &Settings) -> Vec<Item> {
    let rows = settings.rows.iter().filter(|row| row.tip.is_some());
    let mut rows: Vec<&Row> = rows.collect();
    let place = |row: &&Row| HEAVIEST.iter().position(|name| *name == row.name);
    rows.sort_by_key(|row| place(row).unwrap_or(HEAVIEST.len()));
    let found = values(&rows, Some(PATIENCE));
    let tip = |(row, value): (&Row, Option<String>)| {
        let tip = row.tip.as_ref()?;
        let open = Action::to(&row.page, &row.name, &t("Open", &[]));
        let item = Item::new(&row.name, &t(&tip.label, &[])).detail(&t(&tip.help, &[]));
        (value? == tip.value).then(|| item.does(open))
    };
    rows.into_iter().zip(found).filter_map(tip).collect()
}

fn kept() -> PathBuf {
    paths::state().join("settings/pages")
}

fn opens() -> HashMap<String, u64> {
    let text = fs::read_text(&kept(), MOST).unwrap_or_default();
    let line = |line: &str| {
        let (page, count) = line.split_once(' ')?;
        Some((pages::find(page)?.id.to_string(), count.parse().ok()?))
    };
    text.lines().filter_map(line).collect()
}

pub fn opened(page: &str) {
    if page == HOME || pages::find(page).is_none() {
        return;
    }
    let mut counts = opens();
    let count = counts.entry(page.to_string()).or_default();
    *count = count.saturating_add(1);
    let mut lines: Vec<String> = counts
        .iter()
        .map(|(page, count)| format!("{page} {count}\n"))
        .collect();
    lines.sort();
    let path = kept();
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    let done = folder.and_then(|()| fs::write(&path, lines.concat().as_bytes()));
    if let Err(error) = done {
        log::warn(format_args!("{} isn't kept: {error}", path.display()));
    }
}

pub fn describe(list: &mut List) {
    if list.name == PAGES && opens().len() < COUNTED {
        list.section = SHORTCUTS.to_string();
        list.label = SHORTCUTS.to_string();
        list.help = "The pages you open most, once you've opened a few".to_string();
    }
}

fn most_opened(settings: &Settings) -> Vec<Item> {
    let counts = opens();
    let count = |page: &Page| counts.get(page.id).copied().unwrap_or(0);
    let known = |page: &Page| count(page) > 0 || USUAL.contains(&page.id);
    let mut found: Vec<Page> = pages::all()
        .filter(|page| page.id != HOME && settings.shows(page.id) && known(page))
        .collect();
    found.sort_by_key(|page| std::cmp::Reverse(count(page)));
    let item = |page: Page| {
        let open = Action::to(page.id, "", &t("Open", &[]));
        Item::new(page.id, &t(page.label, &[]))
            .detail(&t(page.help, &[]))
            .does(open)
    };
    found.into_iter().take(SHOWN).map(item).collect()
}
