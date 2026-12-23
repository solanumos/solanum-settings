use std::collections::{BTreeMap, HashSet};
use std::fs::Metadata;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use solanum_common::events::{Event, Kind};
use solanum_common::run::Limit;
use solanum_common::words::t;
use solanum_common::{fs, log, paths};

use crate::disks::{self, Mount, Room};
use crate::here::on_path;
use crate::job::{self, Talk};
use crate::walk::{Walk, With};
use crate::{clock, data, entries};

pub const SYSTEM: &str = "system";
pub const APPS: &str = "apps";
pub const SWAP: &str = "swap";
pub const FLATPAK: &str = "flatpak";
pub const FILES: &str = "files";
pub const CACHES: &str = "caches";
const PLACES: [&str; 2] = ["/", "/home"];
const APT: &str = "/var/cache/apt";
const CACHE: &str = "/var/cache";
const LOGS: &str = "/var/log";
const BOOT: &str = "/boot";
const LOCAL: &str = "/usr/local";
const OPT: &str = "/opt";
const SHIPPED: &str = "/usr/share/applications";
const FLATPAKS: &str = "/var/lib/flatpak";
const FOLDERS: usize = 12;
const LARGE: u64 = 100_000_000;
const OLD: i64 = 180 * 24 * 60 * 60;
const MANY: usize = 20;
const LONGEST: Duration = Duration::from_secs(20 * 60);
const MOST: u64 = 4 << 20;
const PATIENCE: u64 = 60;
const LISTED: usize = 32 << 20;
const KIB: u64 = 1024;

static UNKEPT: Mutex<Option<Report>> = Mutex::new(None);

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct Place {
    pub label: String,
    #[serde(default)]
    pub path: Option<PathBuf>,
    #[serde(default)]
    pub named: bool,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct Part {
    pub id: String,
    pub size: u64,
    #[serde(default)]
    pub places: Vec<Place>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct Big {
    pub path: PathBuf,
    pub size: u64,
    pub changed: i64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct Report {
    pub at: i64,
    pub whole: bool,
    pub parts: Vec<Part>,
    pub big: Vec<Big>,
}

pub struct Disk {
    pub at: &'static str,
    pub room: Room,
}

pub fn disks() -> Vec<Disk> {
    let mounts = disks::mounts();
    let mut seen: HashSet<String> = HashSet::new();
    let mut found = Vec::new();
    for at in PLACES {
        let source = disks::over(&mounts, at).map(|mount| mount.source.clone());
        let fresh = seen.insert(source.unwrap_or_else(|| at.to_string()));
        let room = disks::room(Path::new(at)).filter(|_| fresh);
        found.extend(room.map(|room| Disk { at, room }));
    }
    found
}

pub fn on_btrfs(mounts: &[Mount]) -> bool {
    disks::over(mounts, "/").is_some_and(|mount| mount.kind == "btrfs")
}

fn kept() -> PathBuf {
    paths::cache().join("settings/disk-use.json")
}

fn unkept() -> MutexGuard<'static, Option<Report>> {
    UNKEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn last() -> Option<Report> {
    let report = unkept().clone();
    report.or_else(|| serde_json::from_str(&fs::read_text(&kept(), MOST).ok()?).ok())
}

fn write(report: &Report) -> io::Result<()> {
    let path = kept();
    path.parent().map_or(Ok(()), std::fs::create_dir_all)?;
    fs::install(&path, serde_json::to_string(report)?.as_bytes(), 0o600)
}

fn keep(report: &Report) -> io::Result<()> {
    let done = write(report);
    *unkept() = done.is_err().then(|| report.clone());
    done
}

fn dpkg(args: &[&str], stopped: &dyn Fn() -> bool) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let listed = job::unless_stopped(stopped, move || {
        let limit = Limit::secs(PATIENCE).most(LISTED).english();
        limit.capture("dpkg-query", &args)
    });
    let output = listed
        .ok_or_else(|| t("Stopped", &[]))?
        .map_err(|error| t("%s didn't run: %s", &[&"dpkg-query", &error]))?;
    match output.timed_out || output.cut_short {
        true => Err(t("%s took too long", &[&"dpkg-query"])),
        false => Ok(output.text()),
    }
}

pub fn package_sizes(listed: &str) -> BTreeMap<String, u64> {
    let size = |line: &str| {
        let mut fields = line.split('\t');
        let installed = fields.next()?.starts_with("ii");
        let size = fields.next()?.trim().parse::<u64>().unwrap_or(0);
        let name = fields.next()?.to_string();
        installed.then_some((name, size * KIB))
    };
    listed.lines().filter_map(size).collect()
}

pub fn owners(listed: &str, shown: impl Fn(&str) -> bool) -> HashSet<String> {
    let lines = listed.lines();
    let lines = lines.filter(|line| !line.starts_with("diversion "));
    let pairs = lines.filter_map(|line| line.split_once(": "));
    let ours = pairs.filter(|(_, path)| shown(path.trim()));
    let names = ours.flat_map(|(names, _)| names.split(", "));
    names.map(|name| name.trim().to_string()).collect()
}

fn in_menu(path: &str) -> bool {
    let text = fs::read_text(Path::new(path), MOST).unwrap_or_default();
    let values = data::section(&text, entries::HEAD);
    let hides = |key: &str| values.get(key) == Some(&"true");
    !values.is_empty() && !hides("NoDisplay") && !hides("Hidden")
}

fn same_disk(path: &Path, other: &str) -> bool {
    let device = |path: &Path| std::fs::metadata(path).ok().map(|info| info.dev());
    let (one, two) = (device(path), device(Path::new(other)));
    one.is_some() && one == two
}

fn on_root(walk: &mut Walk, path: &Path) -> u64 {
    match same_disk(path, "/") {
        true => walk.size(path),
        false => 0,
    }
}

fn part(id: &str, size: u64) -> Part {
    Part {
        id: id.to_string(),
        size,
        places: Vec::new(),
    }
}

fn packages(walk: &mut Walk, stopped: &dyn Fn() -> bool) -> Result<[Part; 2], String> {
    let format = "${db:Status-Abbrev}\t${Installed-Size}\t${binary:Package}\n";
    let sizes = package_sizes(&dpkg(&["-W", "-f", format], stopped)?);
    let menu = owners(
        &dpkg(&["-S", &format!("{SHIPPED}/*.desktop")], stopped)?,
        in_menu,
    );
    let (mut system, mut apps) = (0, 0);
    for (name, size) in sizes {
        match menu.contains(&name) {
            true => apps += size,
            false => system += size,
        }
    }
    system += on_root(walk, Path::new(BOOT)) + on_root(walk, Path::new(LOCAL));
    let opt = std::fs::read_dir(OPT).into_iter().flatten().flatten();
    apps += opt.map(|entry| on_root(walk, &entry.path())).sum::<u64>();
    Ok([part(SYSTEM, system), part(APPS, apps)])
}

fn swap() -> Option<Part> {
    let files = disks::swaps()
        .into_iter()
        .filter(|swap| swap.kind == "file");
    let size: u64 = files.map(|swap| swap.size).sum();
    (size > 0).then(|| part(SWAP, size))
}

pub fn caches() -> PathBuf {
    let own = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from);
    let own = own.filter(|path| path.is_absolute());
    own.unwrap_or_else(|| paths::home().join(".cache"))
}

fn yours(name: &str) -> PathBuf {
    data::folders(name).into_iter().next().unwrap_or_default()
}

pub fn trash() -> PathBuf {
    yours("Trash")
}

pub fn flatpaks() -> [PathBuf; 2] {
    [PathBuf::from(FLATPAKS), yours("flatpak")]
}

pub fn big_and_old(info: &Metadata, now: i64) -> bool {
    info.is_file() && info.len() >= LARGE && info.mtime() < now - OLD
}

pub fn in_the_open(path: &Path, home: &Path) -> bool {
    let Ok(rest) = path.strip_prefix(home) else {
        return false;
    };
    let hidden = |part: &std::ffi::OsStr| part.to_string_lossy().starts_with('.');
    rest.iter().next().is_some() && !rest.iter().any(hidden)
}

fn biggest(places: &mut [Place]) {
    places.sort_by(|one, two| two.size.cmp(&one.size).then(one.label.cmp(&two.label)));
}

fn folded(mut folders: Vec<Place>, home: &Path) -> Vec<Place> {
    biggest(&mut folders);
    if folders.len() <= FOLDERS {
        return folders;
    }
    let rest = folders.split_off(FOLDERS - 1);
    folders.push(Place {
        label: "Other folders".to_string(),
        path: Some(home.to_path_buf()),
        named: false,
        size: rest.iter().map(|place| place.size).sum(),
    });
    folders
}

fn place(label: &str, path: Option<&Path>, size: u64) -> Place {
    Place {
        label: label.to_string(),
        path: path.map(Path::to_path_buf),
        named: false,
        size,
    }
}

fn together(id: &str, mut places: Vec<Place>) -> Part {
    places.retain(|place| place.size > 0);
    Part {
        id: id.to_string(),
        size: places.iter().map(|place| place.size).sum(),
        places,
    }
}

pub fn files(walk: &mut Walk, home: &Path, skip: &[PathBuf], big: &mut Vec<Big>) -> Part {
    let now = clock::now();
    let (mut folders, mut hidden, mut loose) = (Vec::new(), 0, 0);
    let mut each = |path: &Path, info: &Metadata| {
        let written = path.to_str().is_some();
        if written && big_and_old(info, now) && in_the_open(path, home) {
            big.push(Big {
                path: path.to_path_buf(),
                size: info.len(),
                changed: info.mtime(),
            });
        }
    };
    for entry in std::fs::read_dir(home).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        let size = walk.with(
            &path,
            &mut With {
                skip,
                each: &mut each,
            },
        );
        match name.to_string_lossy() {
            name if name.starts_with('.') => hidden += size,
            name if folder => folders.push(Place {
                label: name.into_owned(),
                path: path.to_str().is_some().then_some(path),
                named: true,
                size,
            }),
            _ => loose += size,
        }
    }
    let mut places = folded(folders, home);
    places.push(place("Hidden folders, with apps' data", None, hidden));
    places.push(place("Files outside any folder", Some(home), loose));
    together(FILES, places)
}

fn kept_by_apps(walk: &mut Walk, trash: &Path) -> Part {
    let cache = caches();
    let apt = [PathBuf::from(APT)];
    let system = walk.with(
        Path::new(CACHE),
        &mut With {
            skip: &apt,
            each: &mut |_, _| {},
        },
    );
    let places = vec![
        place("Your apps' caches", Some(&cache), walk.size(&cache)),
        place("The trash", None, walk.size(trash)),
        place("Downloaded packages", None, walk.size(&apt[0])),
        place("The system's caches", None, system),
        place("The system's logs", None, walk.size(Path::new(LOGS))),
    ];
    let mut part = together(CACHES, places);
    biggest(&mut part.places);
    part
}

fn flatpak(walk: &mut Walk) -> Option<Part> {
    let size = flatpaks().iter().map(|folder| walk.size(folder)).sum();
    (size > 0).then(|| part(FLATPAK, size))
}

pub fn measured(talk: &Talk) -> Option<Report> {
    let busy = |words: &str| (talk.say)(Event::new(Kind::Busy, &t(words, &[])));
    let mut walk = Walk::new(talk.stopped, Some(LONGEST));
    let mut report = Report::default();
    busy("Measuring the system and its apps");
    match packages(&mut walk, talk.stopped) {
        _ if (talk.stopped)() => return None,
        Ok(parts) => report.parts.extend(parts),
        Err(why) => (talk.say)(Event::new(Kind::Warn, &why)),
    }
    report.whole = !report.parts.is_empty();
    report.parts.extend(swap());
    if on_path("flatpak") && !walk.cut {
        busy("Measuring Flatpak");
        report.parts.extend(flatpak(&mut walk));
    }
    let trash = trash();
    if !walk.cut {
        busy("Measuring your files");
        let skip = [caches(), trash.clone(), flatpaks()[1].clone()];
        let part = files(&mut walk, &paths::home(), &skip, &mut report.big);
        report.parts.push(part);
    }
    if !walk.cut {
        busy("Measuring caches and logs");
        report.parts.push(kept_by_apps(&mut walk, &trash));
    }
    if (talk.stopped)() {
        return None;
    }
    report.whole &= !walk.cut;
    report.at = clock::now();
    report.big.sort_by_key(|big| std::cmp::Reverse(big.size));
    report.big.truncate(MANY);
    report
        .parts
        .sort_by_key(|part| std::cmp::Reverse(part.size));
    Some(report)
}

pub fn measure(talk: &Talk) -> Result<(), String> {
    let Some(report) = measured(talk) else {
        let words = t("Stopped, so what was measured before stays", &[]);
        (talk.say)(Event::new(Kind::Skip, &words));
        return Ok(());
    };
    if let Err(error) = keep(&report) {
        log::warn(format_args!("{} isn't kept: {error}", kept().display()));
        let words = t("What was measured can't be kept: %s", &[&error]);
        (talk.say)(Event::new(Kind::Warn, &words));
    }
    (talk.say)(Event::new(Kind::Ok, &t("Measured", &[])));
    Ok(())
}

pub fn forget(path: &Path) {
    let Some(mut report) = last() else {
        return;
    };
    report.big.retain(|big| big.path != path);
    if let Err(error) = keep(&report) {
        log::warn(format_args!("{} isn't kept: {error}", kept().display()));
    }
}

pub fn put_away(path: &Path, home: &Path) -> Result<(), String> {
    let info = path.symlink_metadata();
    let fits = info.is_ok_and(|info| big_and_old(&info, clock::now()));
    let plain = path.is_absolute() && !path.components().any(|part| part == Component::ParentDir);
    if !plain || !in_the_open(path, home) || !fits {
        let words =
            "%s isn't a file of 100 MB or more in your home that hasn't changed in six months";
        return Err(t(words, &[&path.display()]));
    }
    fs::trash(path)
        .map(drop)
        .map_err(|error| t("%s stays where it is: %s", &[&path.display(), &error]))
}
