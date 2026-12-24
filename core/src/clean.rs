use std::collections::BTreeSet;
use std::error::Error;
use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use solanum_common::apt::Run;
use solanum_common::events::{self, Event, Kind};
use solanum_common::lock;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;
use crate::walk::{BLOCK, Walk, With, never};

pub const VERB: &str = "clean";
pub const WHATS: &str = "packages|journal|kernels";
pub const PACKAGES: &str = "packages";
pub const JOURNAL: &str = "journal";
pub const KERNELS: &str = "kernels";
pub const NAMES: &str = "linux-[a-z]{1,16}-[0-9][a-z0-9.+~-]{0,100}(?::[a-z0-9]{1,16})?";
pub const MANY: usize = 64;
pub const DAYS: u64 = 14;
const APT: &str = "/var/cache/apt";
const JOURNALS: &str = "/var/log/journal";
const IMAGE: &str = "linux-image-";
const PARTS: [&str; 5] = [
    IMAGE,
    "linux-headers-",
    "linux-modules-",
    "linux-kbuild-",
    "linux-binary-",
];
const WENT_BACK: &str = "/run/solanum/restore-point";
const TRASHED: [&str; 3] = ["files", "info", "expunged"];
const WEIGHTS: &str = "directorysizes";
const OPEN: u32 = 0o700;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const KIB: u64 = 1024;
const PATIENCE: u64 = 30 * 60;
const ASKING: u64 = 30;

pub fn files_size(folder: &Path) -> u64 {
    let mut total = 0;
    let mut each = |_: &Path, info: &Metadata| {
        if info.is_file() {
            total += info.blocks() * BLOCK;
        }
    };
    let mut with = With {
        skip: &[],
        each: &mut each,
    };
    Walk::new(&never, None).with(folder, &mut with);
    total
}

pub fn apt_size() -> u64 {
    files_size(Path::new(APT))
}

pub fn archived(name: &str) -> bool {
    name.ends_with(".journal~") || (name.ends_with(".journal") && name.contains('@'))
}

pub fn old_journals(root: &Path, before: SystemTime) -> u64 {
    let entries = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten();
    let files = entries(root).flat_map(|machine| entries(&machine.path()).collect::<Vec<_>>());
    let old = files.filter_map(|file| {
        let info = file.metadata().ok()?;
        let named = archived(&file.file_name().to_string_lossy());
        let past = info.modified().is_ok_and(|changed| changed < before);
        (named && info.is_file() && past).then(|| info.blocks() * BLOCK)
    });
    old.sum()
}

pub fn journal_size() -> u64 {
    let before = SystemTime::now().checked_sub(DAY * DAYS as u32);
    before.map_or(0, |before| old_journals(Path::new(JOURNALS), before))
}

pub fn kernel_part(name: &str) -> bool {
    PARTS.iter().any(|part| {
        let rest = name.strip_prefix(part);
        rest.is_some_and(|rest| rest.starts_with(|letter: char| letter.is_ascii_digit()))
    })
}

pub fn old_kernels() -> Result<Vec<String>, String> {
    let plan = Run::new().autoremove().simulate();
    let mut names = plan.map_err(|error| error.to_string())?.remove;
    names.retain(|name| kernel_part(name));
    Ok(names)
}

pub fn kernels_size(names: &[String]) -> u64 {
    if names.is_empty() {
        return 0;
    }
    let mut args = vec!["-W", "-f", "${db:Status-Abbrev}\t${Installed-Size}\n", "--"];
    args.extend(names.iter().map(String::as_str));
    let output = Limit::secs(ASKING).english().capture("dpkg-query", &args);
    let text = output.map(|output| output.text()).unwrap_or_default();
    let size = |line: &str| {
        let (status, size) = line.split_once('\t')?;
        let size = size.trim().parse::<u64>().ok()?;
        status.starts_with("ii").then_some(size * KIB)
    };
    let packages: u64 = text.lines().filter_map(size).sum();
    let releases = names.iter().filter_map(|name| name.strip_prefix(IMAGE));
    let images = releases.map(|release| PathBuf::from(format!("/boot/initrd.img-{release}")));
    packages
        + images
            .map(|image| Walk::new(&never, None).size(&image))
            .sum::<u64>()
}

pub fn same(shown: &[String], now: &[String]) -> bool {
    let sorted = |names: &[String]| names.iter().cloned().collect::<BTreeSet<String>>();
    !shown.is_empty() && sorted(shown) == sorted(now)
}

pub fn changed() -> String {
    t(
        "This changed since it was shown, so nothing was removed: look again",
        &[],
    )
}

pub fn beyond(names: &[String], removed: &[String]) -> Vec<String> {
    let others = removed.iter().filter(|name| !names.contains(name));
    others.cloned().collect()
}

type Done = Result<(), Box<dyn Error>>;

fn remove_kernels(shown: &[String]) -> Done {
    if Path::new(WENT_BACK).exists() {
        let words = "You went back to a restore point, so restart before removing kernels";
        return Err(t(words, &[]).into());
    }
    if !same(shown, &old_kernels()?) {
        return Err(changed().into());
    }
    let names: Vec<&str> = shown.iter().map(String::as_str).collect();
    let run = Run::new().remove(&names);
    let plan = run.simulate()?;
    let more = [
        beyond(shown, &plan.remove),
        plan.install.clone(),
        plan.upgrade.clone(),
    ];
    if let Some(name) = more.concat().first() {
        let words = "Removing the old kernels would also change %s, so nothing was removed";
        return Err(t(words, &[name]).into());
    }
    Ok(run.run(|event| events::send(&event), events::stopped)?)
}

fn trim_journal() -> Done {
    let age = format!("--vacuum-time={DAYS}d");
    let output = Limit::secs(PATIENCE)
        .capture("journalctl", &[&age])
        .map_err(|error| t("%s didn't run: %s", &[&"journalctl", &error]))?;
    if !output.ok() {
        return Err(outside::why("journalctl", &output).into());
    }
    let words = t("The logs older than %d days are gone", &[&DAYS]);
    events::send(&Event::new(Kind::Ok, &words));
    Ok(())
}

pub fn as_root(what: &str, names: &[String]) -> Done {
    if (what == KERNELS) == names.is_empty() {
        let words = "The kernels go by name, and nothing else does";
        return Err(t(words, &[]).into());
    }
    let _held = lock::changing("settings")?;
    match what {
        PACKAGES => Ok(Run::new()
            .clean()
            .run(|event| events::send(&event), events::stopped)?),
        JOURNAL => trim_journal(),
        KERNELS => remove_kernels(names),
        _ => Err(t("%s isn't something to clean up", &[&what]).into()),
    }
}

fn hold(folder: &Path, links: i32) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY | links)
        .open(folder)
}

fn within(held: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", held.as_raw_fd()))
}

fn open_up(held: &File) {
    let mode = held.metadata().map(|info| info.permissions().mode());
    if let Some(mode) = mode.ok().filter(|mode| mode & OPEN != OPEN) {
        let _ = std::fs::set_permissions(within(held), PermissionsExt::from_mode(mode | OPEN));
    }
}

fn stays(shown: &Path, error: &io::Error) -> String {
    t("%s stays: %s", &[&shown.display(), error])
}

fn another_disk(shown: &Path) -> String {
    let words = "%s stays: another disk is mounted there";
    t(words, &[&shown.display()])
}

fn removed(path: &Path, shown: &Path, device: u64, problems: &mut Vec<String>) {
    let folder = match path.symlink_metadata() {
        Ok(info) if info.is_dir() => hold(path, libc::O_NOFOLLOW),
        Ok(_) => {
            let done = std::fs::remove_file(path);
            return problems.extend(done.err().map(|error| stays(shown, &error)));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(error) => Err(error),
    };
    let held = folder.and_then(|held| Ok((held.metadata()?.dev(), held)));
    let held = match held {
        Ok((own, held)) if own == device => held,
        Ok(_) => return problems.push(another_disk(shown)),
        Err(error) => return problems.push(stays(shown, &error)),
    };
    let before = problems.len();
    empty(&held, shown, device, problems);
    if problems.len() == before {
        let done = std::fs::remove_dir(path);
        problems.extend(done.err().map(|error| stays(shown, &error)));
    }
}

fn empty(held: &File, shown: &Path, device: u64, problems: &mut Vec<String>) {
    open_up(held);
    match std::fs::read_dir(within(held)) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let shown = shown.join(entry.file_name());
                removed(&entry.path(), &shown, device, problems);
            }
        }
        Err(error) => problems.push(stays(shown, &error)),
    }
}

fn emptied_at(folder: &Path, shown: &Path) -> Vec<String> {
    let info = match folder.symlink_metadata() {
        Ok(info) => info,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => return vec![stays(shown, &error)],
    };
    if !info.is_dir() {
        let words = "%s stays: it's a link, not a folder of its own";
        return vec![t(words, &[&shown.display()])];
    }
    let mut problems = Vec::new();
    match hold(folder, libc::O_NOFOLLOW) {
        Ok(held) => empty(&held, shown, info.dev(), &mut problems),
        Err(error) => problems.push(stays(shown, &error)),
    }
    problems
}

pub fn emptied(folder: &Path) -> Vec<String> {
    emptied_at(folder, folder)
}

pub fn said(problems: Vec<String>) -> Result<(), String> {
    match problems.as_slice() {
        [] => Ok(()),
        [only] => Err(only.clone()),
        [first, ..] => Err(t("%s, and %d more", &[first, &(problems.len() - 1)])),
    }
}

pub fn trash_size(trash: &Path) -> u64 {
    let mut walk = Walk::new(&never, None);
    let parts = TRASHED.iter().map(|part| trash.join(part));
    parts.map(|part| walk.within(&part)).sum()
}

pub fn empty_trash(trash: &Path) -> Result<(), String> {
    let parts = TRASHED.iter().map(|part| trash.join(part));
    let mut problems: Vec<String> = parts.flat_map(|part| emptied(&part)).collect();
    let weights = trash.join(WEIGHTS);
    match std::fs::remove_file(&weights) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            problems.push(t("%s stays: %s", &[&weights.display(), &error]));
        }
        _ => {}
    }
    said(problems)
}

pub fn caches_ok(caches: &Path, home: &Path) -> bool {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let (caches, home) = (real(caches), real(home));
    caches.is_absolute() && caches.parent().is_some() && !home.starts_with(caches)
}

pub fn empty_cache(caches: &Path, home: &Path, name: &str) -> Result<(), String> {
    let plain = !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0']);
    let held = hold(caches, 0).ok().filter(|_| plain);
    let held = held.filter(|held| caches_ok(caches, home) && caches_ok(&within(held), home));
    let held = held.ok_or_else(|| t("%s isn't a cache of yours", &[&name]))?;
    let (path, shown) = (within(&held).join(name), caches.join(name));
    let info = path.symlink_metadata();
    let info = info.map_err(|_| t("%s isn't there any more", &[&shown.display()]))?;
    if info.is_dir() {
        if held.metadata().is_ok_and(|own| own.dev() != info.dev()) {
            return Err(another_disk(&shown));
        }
        said(emptied_at(&path, &shown))?;
    }
    let done = match info.is_dir() {
        true => std::fs::remove_dir(&path),
        false => std::fs::remove_file(&path),
    };
    done.map_err(|error| stays(&shown, &error))
}
