use solanum_common::run;
use solanum_common::words::t;

use crate::buses;
use crate::drives::{self, Asked, Out, Volume};
use crate::job::Call;
use crate::list::{Action, Item};
use crate::own::Live;
use crate::walk::sized;

const OBJECTS: &str = "/org/freedesktop/UDisks2/block_devices/";

pub const LISTS: &[Live] = &[Live {
    name: "storage.drives",
    here: drives::here,
    read: || {
        let volumes = drives::now(&buses::system()?)?;
        Ok(volumes.iter().map(item).collect())
    },
    inside: None,
    act,
}];

fn id(volume: &Volume) -> &str {
    let path = &volume.block.path;
    path.strip_prefix(OBJECTS).unwrap_or(path)
}

fn label(volume: &Volume) -> String {
    match volume.block.label.as_str() {
        "" => t("%s with no name", &[&sized(volume.block.size)]),
        label => label.to_string(),
    }
}

fn detail(volume: &Volume) -> String {
    let block = &volume.block;
    let mut words = vec![sized(block.size)];
    words.extend(Some(block.kind.clone()).filter(|kind| !kind.is_empty()));
    let on = volume.drive.as_ref().filter(|drive| !drive.name.is_empty());
    words.extend(on.map(|drive| t("on %s", &[&drive.name])));
    let mounts = block.mounts.iter().flatten();
    words.extend(mounts.map(|mount| t("at %s", &[mount])));
    words.join(", ")
}

fn state(volume: &Volume) -> String {
    match &volume.block.mounts {
        None => t("Locked", &[]),
        Some(mounts) if mounts.is_empty() => t("Not mounted", &[]),
        Some(_) => t("Mounted", &[]),
    }
}

fn mounted(volume: &Volume) -> Option<&String> {
    volume.block.mounts.iter().flatten().next()
}

fn item(volume: &Volume) -> Item {
    let label = label(volume);
    let action = |name: &str, words: &str| Action::new(name, &t(words, &[]));
    let mut item = Item::new(id(volume), &label)
        .detail(&detail(volume))
        .value(&state(volume));
    item = match (&volume.block.mounts, mounted(volume)) {
        (None, _) => {
            let question = t("The password for %s", &[&label]);
            item.does(action("unlock", "Unlock").password(&question))
        }
        (Some(_), Some(_)) if volume.stays => item.does(action("open", "Open")),
        (Some(_), Some(_)) => item
            .does(action("open", "Open"))
            .does(action("unmount", "Unmount")),
        (Some(_), None) => item.does(action("mount", "Mount")),
    };
    if volume.locks.is_some() {
        item = item.does(action("lock", "Lock"));
    }
    match volume.out {
        Some(Out::PowerOff) => item.does(action("out", "Power off, to unplug it")),
        Some(Out::Eject) => item.does(action("out", "Eject")),
        None => item,
    }
}

fn open(volume: &Volume) -> Result<(), String> {
    let mount = mounted(volume);
    let mount = mount.ok_or_else(|| t("%s isn't mounted", &[&label(volume)]))?;
    run::detach("xdg-open", &[mount])
        .map_err(|error| t("%s didn't start: %s", &[&"xdg-open", &error]))
}

fn act(call: &Call) -> Result<(), String> {
    let bus = buses::system()?;
    let volumes = drives::now(&bus)?;
    let volume = volumes.iter().find(|volume| id(volume) == call.item);
    let volume = volume.ok_or_else(|| t("%s isn't plugged in any more", &[&call.item]))?;
    let asked = Asked::on(&bus);
    let path = &volume.block.path;
    let writing = || call.busy(&t("Writing what's left to it", &[]));
    match call.action {
        "open" => open(volume),
        "mount" => asked.mount(path).map(drop),
        "unlock" => {
            let clear = asked.unlock(path, call.text)?;
            let mounted = asked.mount(&clear);
            let words = "It's unlocked, but can't be mounted: %s";
            mounted.map(drop).map_err(|why| t(words, &[&why]))
        }
        "unmount" => {
            writing();
            asked.leave(volume)
        }
        "lock" => {
            writing();
            asked.lock(volume)
        }
        _ => {
            writing();
            asked.take_out(&volumes, volume)
        }
    }
}
