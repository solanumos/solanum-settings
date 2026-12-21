use std::path::{Path, PathBuf};

use solanum_common::run;
use solanum_common::words::t;

use super::home;
use crate::here::on_path;
use crate::list::{Action, Item};
use crate::own::Live;
use crate::parts::read;
use crate::shipped::{self, Package};

const DEBIAN: &str = "/etc/debian_version";
const KERNEL: &str = "/proc/sys/kernel/osrelease";
const COPIER: &str = "wl-copy";
const LICENSE: &str = "license ";
const DPKG: &str = "dpkg-query";

pub const LISTS: &[Live] = &[
    Live {
        name: "about.system",
        here: || true,
        read: || Ok(system()),
        inside: None,
        act: |_| copy(),
    },
    Live {
        name: "about.packages",
        here: || on_path(DPKG),
        read: || Ok(shipped::packages()?.iter().map(package).collect()),
        inside: None,
        act: |call| open(call.action),
    },
];

fn system() -> Vec<Item> {
    let debian = read(Path::new(DEBIAN));
    let built = t("Built on Debian %s. Not part of Debian", &[&debian]);
    let version = Item::new("version", &t("Version", &[])).value(&home::system());
    let kernel = Item::new("kernel", &t("Kernel", &[]));
    vec![
        version.detail(&built),
        kernel.value(&format!("Linux {}", read(Path::new(KERNEL)))),
    ]
}

fn details() -> String {
    let words = |item: &Item| format!("{}: {}", item.label, item.value);
    let mut lines: Vec<String> = system().iter().map(words).collect();
    let packages = shipped::packages().unwrap_or_default();
    let package = |package: &Package| format!("{}: {}", package.name, package.version);
    lines.extend(packages.iter().map(package));
    lines.join("\n")
}

fn copy() -> Result<(), String> {
    run::detach(COPIER, &["--", &details()])
        .map_err(|error| t("%s didn't start: %s", &[&COPIER, &error]))
}

fn licence(name: &str) -> Action {
    Action::new(&format!("{LICENSE}{name}"), &t("Licence", &[]))
}

fn package(package: &Package) -> Item {
    let item = Item::new(&package.name, &package.name)
        .detail(&package.words)
        .value(&package.version);
    match shipped::copyright(&package.name) {
        Some(_) => item.does(licence(&package.name)),
        None => item,
    }
}

fn file(action: &str) -> Option<PathBuf> {
    shipped::copyright(action.strip_prefix(LICENSE)?)
}

fn open(action: &str) -> Result<(), String> {
    let file = file(action);
    let file = file.ok_or_else(|| t("Its file isn't on this computer", &[]))?;
    run::detach("xdg-open", &[&file])
        .map_err(|error| t("%s didn't start: %s", &[&"xdg-open", &error]))
}
