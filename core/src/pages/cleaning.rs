use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use solanum_common::paths;
use solanum_common::status::Status;
use solanum_common::words::t;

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
const JOURNALS: &str = "/var/log/journal";
const KEPT: Duration = Duration::from_secs(5 * 60);
const LEAST: u64 = 1_000_000;
const MANY: usize = 40;

type Found = Result<(u64, Vec<String>), String>;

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
        find: || Ok((clean::apt_size(), Vec::new())),
        label: "Downloaded packages",
        help: "Debian packages apt kept after installing them; it downloads one again if it needs it",
        press: "Delete",
        question: "Delete the downloaded packages?",
    },
    Kind {
        id: clean::JOURNAL,
        here: || Path::new(JOURNALS).is_dir(),
        find: || Ok((clean::journal_size(), Vec::new())),
        label: "Old logs",
        help: "The system's logs from more than 14 days ago; newer ones stay, for when something goes wrong",
        press: "Delete",
        question: "Delete the logs older than 14 days?",
    },
    Kind {
        id: clean::KERNELS,
        here: || on_path("apt-get"),
        find: || {
            let names = clean::old_kernels()?;
            Ok((clean::kernels_size(&names), names))
        },
        label: "Old kernels",
        help: "The ones apt no longer needs; the one running, the newest and one you keep stay",
        press: "Remove",
        question: "Remove the old kernels?",
    },
    Kind {
        id: FLATPAK,
        here: || on_path(FLATPAK),
        find: || {
            let unused = unused();
            let name = |each: &Ref| format!("{} {}", each.id, each.branch);
            Ok((runtimes::size(&unused), unused.iter().map(name).collect()))
        },
        label: "Unused Flatpak runtimes",
        help: "What no Flatpak app needs any more",
        press: "Remove",
        question: "Remove the runtimes no Flatpak app needs?",
    },
    Kind {
        id: TRASH,
        here: || true,
        find: || Ok((clean::trash_size(&usage::trash()), Vec::new())),
        label: "The trash",
        help: "What you deleted in the file manager",
        press: "Empty",
        question: "Empty the trash? What's in it is gone for good.",
    },
    Kind {
        id: THUMBNAILS,
        here: || true,
        find: || {
            let folder = thumbnails();
            let size = folder.map(|folder| Walk::new(&never, None).within(&folder));
            Ok((size.unwrap_or(0), Vec::new()))
        },
        label: "Thumbnails",
        help: "Small pictures of your files; the file manager makes them again when it needs them",
        press: "Delete",
        question: "Delete the thumbnails?",
    },
    Kind {
        id: CACHES,
        here: || true,
        find: || {
            let kept = kept_by_apps();
            Ok((kept.iter().map(|(_, size)| size).sum(), Vec::new()))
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
        FOUND.lock().unwrap_or_else(PoisonError::into_inner).take();
        done
    },
}];

type Seen = Vec<(&'static Kind, Found)>;

static FOUND: Mutex<Option<(Instant, Seen)>> = Mutex::new(None);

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
    let mut kept = FOUND.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, seen)) = kept.as_ref().filter(|(at, _)| at.elapsed() < KEPT) {
        return seen.clone();
    }
    let here = KINDS.iter().filter(|kind| (kind.here)());
    let seen: Seen = thread::scope(|scope| {
        let looking: Vec<_> = here
            .map(|kind| (kind, scope.spawn(|| (kind.find)())))
            .collect();
        let done = looking.into_iter().map(|(kind, look)| {
            let failed = || Err(t("It can't be measured", &[]));
            (kind, look.join().unwrap_or_else(|_| failed()))
        });
        done.collect()
    });
    *kept = Some((Instant::now(), seen.clone()));
    seen
}

fn item(kind: &Kind, found: &Found) -> Item {
    let item = Item::new(kind.id, &t(kind.label, &[]));
    let help = t(kind.help, &[]);
    let (size, names) = match found {
        Ok(found) => found,
        Err(why) => {
            let mut item = item.detail(why);
            item.mark = Some(Status::Warn);
            return item;
        }
    };
    let detail = match names.as_slice() {
        [] => help,
        names => format!("{help}: {}", names.join(", ")),
    };
    let item = item.detail(&detail);
    if *size == 0 && names.is_empty() {
        return item.value(&t("Nothing", &[]));
    }
    let press = t(kind.press, &[]);
    let action = match kind.question {
        "" => Action::inside(&press),
        question => {
            let mut action = Action::new("clean", &press).sure(&t(question, &[]));
            action.steps = true;
            action
        }
    };
    item.value(&sized(*size)).does(action)
}

fn within(id: &str) -> Result<Vec<Item>, String> {
    if id != CACHES {
        return Err(t("%s has nothing inside", &[&id]));
    }
    let item = |(name, size): (String, u64)| {
        let question = t(
            "Delete the cache %s? Close the app first; it makes it again when it needs it.",
            &[&name],
        );
        let delete = Action::new(&format!("{DELETE}{name}"), &t("Delete", &[]));
        Item::new(&name, &name)
            .value(&sized(size))
            .does(delete.sure(&question))
    };
    Ok(kept_by_apps().into_iter().take(MANY).map(item).collect())
}

fn remove_unused(call: &Call) -> Result<(), String> {
    let unused = unused();
    for (system, scope) in [(true, "--system"), (false, "--user")] {
        if unused.iter().any(|each| each.system == system) {
            call.busy(&t("Removing the unused runtimes", &[]));
            let args = ["uninstall", scope, "--unused", "--assumeyes"];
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
    match call.item {
        clean::PACKAGES | clean::JOURNAL | clean::KERNELS => {
            root::steps(clean::VERB, &[call.item], call.talk)
        }
        FLATPAK => remove_unused(call),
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
