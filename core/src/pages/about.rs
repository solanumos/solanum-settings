use std::path::{Path, PathBuf};

use solanum_common::paths;
use solanum_common::words::t;

use super::home;
use crate::desktop;
use crate::here::on_path;
use crate::job::{self, Call};
use crate::json;
use crate::list::{Action, Item};
use crate::own::Live;
use crate::parts::read;
use crate::shipped::{self, Package, Work};
use crate::{carry, words};

const DEBIAN: &str = "/etc/debian_version";
const KERNEL: &str = "/proc/sys/kernel/osrelease";
const COPIER: &str = "wl-copy";
const RESET: &str = "solanum-reset";
const BUILT: &str = "built";
const LICENSE: &str = "license ";
const CREDITS: &str = "credits ";
const DPKG: &str = "dpkg-query";
const WHOLE: &str = "solanum";
const WORKS: [(&str, &str); 3] = [
    ("Departure Mono", "Departure Mono, the pixel letters"),
    ("starship", "The colours of the theme starship"),
    ("theme colours", "Colours of some themes and app settings"),
];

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
    Live {
        name: "about.credits",
        here: || on_path(DPKG),
        read: credits,
        inside: Some(|id| match id {
            BUILT => Ok(shipped::built_on()?
                .iter()
                .map(|name| program(name))
                .collect()),
            other => Err(t("%s has nothing inside", &[&other])),
        }),
        act: |call| open(call.action),
    },
    Live {
        name: "about.settings",
        here: || true,
        read: || Ok(Vec::new()),
        inside: None,
        act: |call: &Call| {
            let path = words::unfolded(call.text.trim());
            let path = Path::new(&path);
            match call.action {
                "save" => carry::save(call, &paths::home(), path),
                _ => carry::load(call, &paths::home(), path),
            }
        },
    },
    Live {
        name: "about.undo",
        here: || on_path(RESET),
        read: || Ok(last_reset()?.into_iter().collect()),
        inside: None,
        act: |call| {
            let command = json::command(RESET, &["undo", "--events"]);
            job::steps(&command, call.talk)
        },
    },
];

fn release() -> String {
    let packages = shipped::packages().unwrap_or_default();
    let whole = packages.iter().find(|package| package.name == WHOLE);
    let number = whole.and_then(|package| package.version.split(['-', '+', '~']).next());
    number.unwrap_or_default().to_string()
}

fn system() -> Vec<Item> {
    let debian = read(Path::new(DEBIAN));
    let built = t("Built on Debian %s. Not part of Debian", &[&debian]);
    let system = format!("{} {}", home::system(), release());
    let version = Item::new("version", &t("Version", &[])).value(system.trim());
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
    desktop::start(COPIER, &["--", &details()])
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

fn program(name: &str) -> Item {
    let license = shipped::license(name);
    let item = Item::new(name, name);
    match shipped::copyright(name) {
        Some(_) if license.is_empty() => item.value(&t("In its file", &[])).does(licence(name)),
        Some(_) => item.value(&license).does(licence(name)),
        None => item,
    }
}

fn plain(what: &str) -> String {
    let known = WORKS.iter().find(|(word, _)| what.contains(word));
    known.map_or(what.to_string(), |(_, words)| t(words, &[]))
}

fn work(package: &str, at: usize, work: &Work) -> Item {
    let name = work.holder.split(" (").next().unwrap_or(&work.holder);
    Item::new(&format!("{package} {at}"), name)
        .detail(&plain(&work.what))
        .value(&work.license)
        .does(licence(package))
}

fn credits() -> Result<Vec<Item>, String> {
    let own = Item::new("solanum", &t("Solanum, made by Ahmad", &[]));
    let mut items = vec![own.value("GPL-3.0")];
    for (package, works) in shipped::works()? {
        let each = works.iter().enumerate();
        for item in each.map(|(at, each)| work(&package, at, each)) {
            let same = |other: &Item| other.label == item.label && other.detail == item.detail;
            if !items.iter().any(same) {
                items.push(item);
            }
        }
    }
    for package in shipped::packages()? {
        if shipped::credits(&package.name).is_some() {
            let label = t("More credits, from %s", &[&package.name]);
            let open = Action::new(&format!("{CREDITS}{}", package.name), &t("Open", &[]));
            items.push(Item::new(&format!("{} more", package.name), &label).does(open));
        }
    }
    let count = shipped::built_on()?.len();
    let built = Item::new(BUILT, &t("The programs Solanum is built on", &[]));
    let words = "%d of them, each with its licence";
    items.push(
        built
            .detail(&t(words, &[&count]))
            .does(Action::inside(&t("Show", &[]))),
    );
    Ok(items)
}

fn file(action: &str) -> Option<PathBuf> {
    if let Some(name) = action.strip_prefix(LICENSE) {
        return shipped::copyright(name);
    }
    shipped::credits(action.strip_prefix(CREDITS)?).filter(|path| path.is_file())
}

fn open(action: &str) -> Result<(), String> {
    let file = file(action);
    let file = file.ok_or_else(|| t("Its file isn't on this computer", &[]))?;
    desktop::start("xdg-open", &[&file])
}

fn last_reset() -> Result<Option<Item>, String> {
    let found = json::from(RESET, &["list", "--json"])?;
    let undo = &found["undo"];
    if undo.is_null() {
        return Ok(None);
    }
    let tools = json::texts(&undo["tools"]).join(", ");
    let question = "Put back what was yours before then? What came since is put aside.";
    let action = Action::new("undo", &t("Put it back", &[])).sure(&t(question, &[]));
    let item = Item::new("undo", &t("Before %s", &[&json::text(&undo["when"])]));
    let action = Action {
        steps: true,
        ..action
    };
    Ok(Some(item.detail(&tools).does(action)))
}
