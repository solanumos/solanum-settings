use std::path::Path;

use solanum_common::paths;
use solanum_common::run;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::here::on_path;
use crate::job::Call;
use crate::json;
use crate::list::{Action, Item};
use crate::own::Live;
use crate::usage::{self, Big, Disk, Part, Place, Report};
use crate::walk::sized;
use crate::{clock, disks, words};

const RESTORE: &str = "solanum-restore";
const OPEN: &str = "open ";
const FULL: u64 = 85;

pub const LISTS: &[Live] = &[
    Live {
        name: "storage.use",
        here: || true,
        read: || Ok(used()),
        inside: Some(within),
        act: |call: &Call| match call.action.strip_prefix(OPEN) {
            Some(path) => open(path),
            None => usage::measure(call.talk),
        },
    },
    Live {
        name: "storage.big",
        here: || true,
        read: || {
            let report = usage::last().unwrap_or_default();
            let here = report.big.iter().filter(|big| big.path.is_file());
            Ok(here.map(big).collect())
        },
        inside: None,
        act: |call| put_away(Path::new(call.item)),
    },
];

const PARTS: [(&str, &str, &str); 6] = [
    (
        usage::SYSTEM,
        "The system",
        "Debian, Solanum and the programs they run on",
    ),
    (
        usage::APPS,
        "Apps",
        "The apps in the menu that came from Debian, and those in /opt",
    ),
    (
        usage::FLATPAK,
        "Flatpak",
        "Apps from Flathub, and the runtimes they run on",
    ),
    (usage::FILES, "Your files", "Your home folder, by folder"),
    (
        usage::CACHES,
        "Caches and logs",
        "What apps and the system keep to be quicker, what they write down, and the trash",
    ),
    (
        usage::SWAP,
        "The swap file",
        "Disk space kept as more memory",
    ),
];

fn disk(disk: &Disk, alone: bool) -> Item {
    let label = match alone {
        true => t("The disk", &[]),
        false => t("The disk with %s", &[&disk.at]),
    };
    let room = disk.room;
    let percent = room.used * 100 / (room.used + room.free).max(1);
    let words = "%s used of %s, %s free";
    let [used, total, free] = [room.used, room.total, room.free].map(sized);
    let detail = t(words, &[&used, &total, &free]);
    let mut item = Item::new(&format!("disk {}", disk.at), &label)
        .detail(&detail)
        .value(&t("%s%% full", &[&percent]))
        .share(room.used, room.used + room.free);
    item.mark = (percent >= FULL).then_some(Status::Warn);
    item
}

fn part(part: &Part, used: u64) -> Option<Item> {
    let (id, label, help) = PARTS.iter().find(|(id, ..)| *id == part.id)?;
    let item = Item::new(id, &t(label, &[]))
        .detail(&t(help, &[]))
        .value(&sized(part.size))
        .share(part.size, used);
    Some(match part.places.is_empty() {
        true => item,
        false => item.does(Action::inside(&t("Show", &[]))),
    })
}

fn points() -> Option<Item> {
    let listed = on_path(RESTORE).then(|| json::from(RESTORE, &["list", "--json"]))?;
    let count = listed.ok()?["points"].as_array()?.len();
    let words = "%d of them; how much they hold can't be told";
    let open = Action::to("restore", "restore.points", &t("Open", &[]));
    let item = Item::new("points", &t("Restore points", &[]));
    (count > 0).then(|| item.detail(&t(words, &[&count])).does(open))
}

fn other(report: &Report, used: u64) -> Option<Item> {
    let counted: u64 = report.parts.iter().map(|part| part.size).sum();
    let left = used.checked_sub(counted).filter(|left| *left > 0)?;
    let help = "Other people's files, containers, and what can't be told apart";
    Some(
        Item::new("other", &t("Everything else", &[]))
            .detail(&t(help, &[]))
            .value(&sized(left))
            .share(left, used),
    )
}

fn measured(report: &Report, btrfs: bool) -> Item {
    let words = match (report.whole, btrfs) {
        (false, _) => "Not all of it could be measured, so some sizes are less than they are",
        (true, true) => {
            "Sizes are before btrfs compresses them, so together they can come to more than the disk uses"
        }
        (true, false) => "Sizes change as you work; measure again for new ones",
    };
    let item = Item::new("measured", &t("Measured", &[]));
    item.detail(&t(words, &[])).value(&clock::when(report.at))
}

fn used() -> Vec<Item> {
    let disks = usage::disks();
    let alone = disks.len() == 1;
    let used: u64 = disks.iter().map(|disk| disk.room.used).sum();
    let mut items: Vec<Item> = disks.iter().map(|each| disk(each, alone)).collect();
    let Some(report) = usage::last() else {
        return items;
    };
    let btrfs = usage::on_btrfs(&disks::mounts());
    let counted: u64 = report.parts.iter().map(|part| part.size).sum();
    let whole = used.max(counted);
    items.extend(report.parts.iter().filter_map(|each| part(each, whole)));
    items.extend(points());
    if report.whole && !btrfs {
        items.extend(other(&report, used));
    }
    items.push(measured(&report, btrfs));
    items
}

fn found(id: &str) -> Result<Part, String> {
    let parts = usage::last().unwrap_or_default().parts.into_iter();
    let part = parts.into_iter().find(|part| part.id == id);
    part.ok_or_else(|| t("%s hasn't been measured yet", &[&id]))
}

fn place(place: &Place, whole: u64) -> Item {
    let label = match place.named {
        true => place.label.clone(),
        false => t(&place.label, &[]),
    };
    let path = place.path.as_ref().map(|path| path.display().to_string());
    let id = path.as_deref().filter(|_| place.named).unwrap_or(&label);
    let item = Item::new(id, &label)
        .value(&sized(place.size))
        .share(place.size, whole);
    match path {
        Some(path) => item.does(Action::new(&format!("{OPEN}{path}"), &t("Open", &[]))),
        None => item,
    }
}

fn within(id: &str) -> Result<Vec<Item>, String> {
    let part = found(id)?;
    let places = part.places.iter();
    Ok(places.map(|each| place(each, part.size)).collect())
}

fn open(path: &str) -> Result<(), String> {
    let report = usage::last().unwrap_or_default();
    let mut places = report.parts.iter().flat_map(|part| &part.places);
    let path = Path::new(path);
    if !places.any(|place| place.path.as_deref() == Some(path)) || !path.is_dir() {
        return Err(t("%s isn't there any more", &[&path.display()]));
    }
    run::detach("xdg-open", &[path])
        .map_err(|error| t("%s didn't start: %s", &[&"xdg-open", &error]))
}

fn big(big: &Big) -> Item {
    let name = words::home(&big.path);
    let trash = Action::new("trash", &t("Move to the Trash", &[]));
    let changed = t("Changed on %s", &[&clock::day(big.changed)]);
    Item::new(&big.path.display().to_string(), &name)
        .detail(&changed)
        .value(&sized(big.size))
        .does(trash.sure(&t("Move %s to the Trash?", &[&name])))
}

fn put_away(path: &Path) -> Result<(), String> {
    let report = usage::last().unwrap_or_default();
    if !report.big.iter().any(|big| big.path == path) {
        return Err(t("%s isn't there any more", &[&path.display()]));
    }
    usage::put_away(path, &paths::home())?;
    usage::forget(path);
    Ok(())
}
