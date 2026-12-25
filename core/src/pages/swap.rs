use solanum_common::words::t;

use crate::disks::{self, Swap};
use crate::list::Item;
use crate::own::{Live, Own};
use crate::walk::sized;
use crate::{root, swap, zram};

pub const ROWS: &[Own] = &[
    Own {
        name: "storage.zram",
        here: zram::here,
        get: zram::now,
        set: |size| root::run(swap::VERB, &[swap::ZRAM, size]),
        choices: Some(zram::sizes),
    },
    Own {
        name: "storage.swap-file",
        here: swap::here,
        get: swap::now,
        set: |size| root::run(swap::VERB, &[swap::FILE, size]),
        choices: Some(swap::sizes),
    },
];

pub const LISTS: &[Live] = &[Live {
    name: "storage.swaps",
    here: || true,
    read: || Ok(disks::swaps().iter().map(item).collect()),
    inside: None,
    act: |_| Ok(()),
}];

fn item(swap: &Swap) -> Item {
    let label = match swap.name.strip_prefix("/dev/zram") {
        Some(_) => t("Compressed memory", &[]),
        None if swap.name.starts_with("/dev/") => t("Swap partition", &[]),
        None => t("Swap file", &[]),
    };
    let [used, size] = [swap.used, swap.size].map(sized);
    Item::new(&swap.name, &label)
        .detail(&t("%s used of %s, %s", &[&used, &size, &swap.name]))
        .share(swap.used, swap.size)
}
