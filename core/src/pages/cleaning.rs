use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use solanum_common::paths;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::fresh::Fresh;
use crate::here::on_path;
use crate::job::{self, Call};
use crate::json;
use crate::list::{Action, Item};
use crate::own::Live;
use crate::runtimes::{self, Ref};
use crate::walk::{Walk, never, sized};
use crate::{clean, root, usage};

const FLATPAK: &str = "flatpak";
const TRASH: &str = "trash";
const THUMBNAILS: &str = "thumbnails";
const CACHES: &str = "caches";
const DELETE: &str = "delete ";
const CLEAN: &str = "clean";
const JOURNALS: &str = "/var/log/journal";
const KEPT: Duration = Duration::from_secs(5 * 60);
const LEAST: u64 = 1_000_000;
const MANY: usize = 40;

type Found = Result<Held, String>;

#[derive(Clone, Default)]
struct Held {
    size: u64,
    shown: Vec<String>,
    names: Vec<String>,
}

struct Kind {
    id: &'static str,
    here: fn() -> bool,
    find: fn() -> Found,
    label: &'static str,
    help: &'static str,
    press: &'static str,
    question: &'static str,
}

const KINDS: [Kind; 7] = [
    Kind {
        id: clean::PACKAGES,
        here: || on_path("apt-get"),
        find: || Ok(sized_at(clean::apt_size())),
        label: "Downloaded packages",
        help: "What apt kept after installing. It downloads one again if it needs it",
        press: "Delete",
        question: "Delete the downloaded packages? Debian downloads one again if it needs it",
    },
    Kind {
        id: clean::JOURNAL,
        here: || Path::new(JOURNALS).is_dir(),
        find: || Ok(sized_at(clean::journal_size())),
        label: "Old logs",
        help: "From more than 14 days ago. Newer ones stay, for when something goes wrong",
        press: "Delete",
        question: "Delete the logs older than 14 days? It can't be undone",
    },
    Kind {
        id: clean::KERNELS,
        here: || on_path("apt-get"),
        find: || {
            let names = clean::old_kernels()?;
            Ok(Held {
                size: clean::kernels_size(&names),
                shown: names.clone(),
                names,
            })
        },
        label: "Old kernels",
        help: "The one running, the newest and one you keep stay",
        press: "Remove",
        question: "Remove the old kernels? The one running and the newest stay. These go:",
    },
    Kind {
        id: FLATPAK,
        here: || on_path(FLATPAK),
        find: || {
            let unused = unused();
            let name = |each: &Ref| format!("{} {}", each.id, each.branch);
            Ok(Held {
                size: runtimes::size(&unused),
                shown: unused.iter().map(name).collect(),
                names: unused.iter().map(Ref::whole).collect(),
            })
        },
        label: "Unused Flatpak runtimes",
        help: "What no Flatpak app needs any more",
        press: "Remove",
        question: "Remove the runtimes no Flatpak app needs? These go:",
    },
    Kind {
        id: TRASH,
        here: || true,
        find: || Ok(sized_at(clean::trash_size(&usage::trash()))),
        label: "The trash",
        help: "What you deleted in the file manager",
        press: "Empty",
        question: "Empty the trash? It can't be undone",
    },
    Kind {
        id: THUMBNAILS,
        here: || true,
        find: || {
            let folder = thumbnails();
            let size = folder.map(|folder| Walk::new(&never, None).within(&folder));
            Ok(sized_at(size.unwrap_or(0)))
        },
        label: "Thumbnails",
        help: "Small pictures of your files. The file manager makes them again",
        press: "Delete",
        question: "Delete the thumbnails? The file manager makes them again when it needs them",
    },
    Kind {
        id: CACHES,
        here: || true,
        find: || {
            let kept = kept_by_apps();
            Ok(sized_at(kept.iter().map(|(_, size)| size).sum()))
        },
        label: "Your apps' caches",
        help: "What each app keeps to be quicker, one by one",
        press: "Show",
        question: "",
    },
];

pub const LISTS: &[Live] = &[Live {
    name: "storage.clean",
    here: || true,
    read: || {
        Ok(found()
            .iter()
            .map(|(kind, found)| item(kind, found))
            .collect())
    },
    inside: Some(within),
    act: |call| {
        let done = act(call);
        FOUND.forget();
        done
    },
}];

type Seen = Vec<(&'static Kind, Found)>;

static FOUND: Fresh<Seen> = Fresh::new();

fn sized_at(size: u64) -> Held {
    Held {
        size,
        ..Held::default()
    }
}

fn unused() -> Vec<Ref> {
    let [system, yours] = usage::flatpaks();
    let mut refs = runtimes::installed(&system, true);
    refs.extend(runtimes::installed(&yours, false));
    let pinned = [runtimes::pinned(&system), runtimes::pinned(&yours)].concat();
    runtimes::unused(&refs, &pinned)
}

fn thumbnails() -> Option<PathBuf> {
    let caches = usage::caches();
    clean::caches_ok(&caches, &paths::home()).then(|| caches.join(THUMBNAILS))
}

fn kept_by_apps() -> Vec<(String, u64)> {
    let folder = usage::caches();
    if !clean::caches_ok(&folder, &paths::home()) {
        return Vec::new();
    }
    let mut walk = Walk::new(&never, None);
    let entries = std::fs::read_dir(&folder).into_iter().flatten().flatten();
    let names = entries.filter_map(|entry| entry.file_name().into_string().ok());
    let names = names.filter(|name| name != THUMBNAILS);
    let mut kept: Vec<(String, u64)> = names
        .map(|name| {
            let size = walk.size(&folder.join(&name));
            (name, size)
        })
        .filter(|(_, size)| *size >= LEAST)
        .collect();
    kept.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
    kept
}

fn found() -> Seen {
    FOUND.get(KEPT, || {
        let here = KINDS.iter().filter(|kind| (kind.here)());
        thread::scope(|scope| {
            let looking: Vec<_> = here
                .map(|kind| (kind, scope.spawn(|| (kind.find)())))
                .collect();
            let done = looking.into_iter().map(|(kind, look)| {
                let failed = || Err(t("It can't be measured", &[]));
                (kind, look.join().unwrap_or_else(|_| failed()))
            });
            done.collect()
        })
    })
}

fn item(kind: &Kind, found: &Found) -> Item {
    let item = Item::new(kind.id, &t(kind.label, &[]));
    let help = t(kind.help, &[]);
    let held = match found {
        Ok(held) => held,
        Err(why) => {
            let mut item = item.detail(why);
            item.mark = Some(Status::Warn);
            return item;
        }
    };
    let shown = held.shown.join(", ");
    let item = item.detail(&match shown.as_str() {
        "" => help,
        shown => format!("{help}: {shown}"),
    });
    if held.size == 0 && shown.is_empty() {
        return item.value(&t("Nothing", &[]));
    }
    let press = t(kind.press, &[]);
    let action = match kind.question {
        "" => Action::inside(&press),
        question => {
            let name = [CLEAN.to_string()].into_iter().chain(held.names.clone());
            let name = name.collect::<Vec<_>>().join(" ");
            let question = format!("{} {shown}", t(question, &[]));
            let mut action = Action::new(&name, &press).sure(question.trim_end());
            action.steps = true;
            action
        }
    };
    item.value(&sized(held.size)).does(action)
}

fn within(id: &str) -> Result<Vec<Item>, String> {
    if id != CACHES {
        return Err(t("%s has nothing inside", &[&id]));
    }
    let item = |(name, size): (String, u64)| {
        let question = t(
            "Delete the cache %s? Close the app first. It makes a new one when it needs it",
            &[&name],
        );
        let delete = Action::new(&format!("{DELETE}{name}"), &t("Delete", &[]));
        Item::new(&name, &name)
            .value(&sized(size))
            .does(delete.sure(&question))
    };
    Ok(kept_by_apps().into_iter().take(MANY).map(item).collect())
}

fn remove_unused(call: &Call, shown: &[String]) -> Result<(), String> {
    let now: Vec<String> = unused().iter().map(Ref::whole).collect();
    if !clean::same(shown, &now) {
        return Err(clean::changed());
    }
    for (system, scope) in [(true, "--system"), (false, "--user")] {
        let names = runtimes::placed(shown, system);
        if !names.is_empty() {
            call.busy(&t("Removing the unused runtimes", &[]));
            let mut args = vec!["uninstall", scope, "--runtime", "--no-related"];
            args.push("--assumeyes");
            args.extend(names);
            job::plain(&json::command(FLATPAK, &args), None)?;
        }
    }
    Ok(())
}

fn emptied(folder: &Path) -> Result<(), String> {
    clean::said(clean::emptied(folder))
}

fn act(call: &Call) -> Result<(), String> {
    if let Some(name) = call.action.strip_prefix(DELETE) {
        return clean::empty_cache(&usage::caches(), &paths::home(), name);
    }
    let names = call.action.strip_prefix(CLEAN).unwrap_or_default();
    let names: Vec<String> = names.split_whitespace().map(str::to_string).collect();
    match call.item {
        clean::PACKAGES | clean::JOURNAL | clean::KERNELS => {
            let names = names.iter().map(String::as_str);
            let args: Vec<&str> = std::iter::once(call.item).chain(names).collect();
            root::steps(clean::VERB, &args, call.talk)
        }
        FLATPAK => remove_unused(call, &names),
        TRASH => {
            call.busy(&t("Emptying the trash", &[]));
            clean::empty_trash(&usage::trash())
        }
        THUMBNAILS => {
            call.busy(&t("Deleting the thumbnails", &[]));
            thumbnails().map_or(Ok(()), |folder| emptied(&folder))
        }
        other => Err(t("%s isn't something to clean up", &[&other])),
    }
}
