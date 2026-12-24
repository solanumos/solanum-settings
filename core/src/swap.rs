use std::fs::OpenOptions;
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use solanum_common::run::Limit;
use solanum_common::words::t;
use solanum_common::{fs, lock};

use crate::disks::{self, Mount, Swap};
use crate::outside;
use crate::values::NO;
use crate::walk::sized;
use crate::zram;

pub const VERB: &str = "swap";
pub const WHATS: &str = "file|zram";
pub const SIZES: &str = "no|usual|[1-9][0-9]{0,2}";
pub const FILE: &str = "file";
pub const ZRAM: &str = "zram";
pub const GIB: u64 = 1 << 30;
const SUBVOLUME: &str = "/@swap";
const FOLDER: &str = "/swap";
const NAME: &str = "swapfile";
const NEW: &str = ".swapfile-new";
const BEFORE: &str = ".swapfile-before";
const UNITS: &str = "/etc/systemd/system";
const FSTAB: &str = "/etc/fstab";
const MEMORY: &str = "/proc/meminfo";
const PLAIN: [&str; 2] = ["ext4", "xfs"];
const SPARE: u64 = 2 * GIB;
const MOST: u64 = 1 << 20;
const PATIENCE: u64 = 20 * 60;

pub type Run<'a> = &'a dyn Fn(&str, &[&str]) -> Result<(), String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub folder: PathBuf,
    pub btrfs: bool,
}

pub struct Swapper<'a> {
    pub place: Place,
    pub units: PathBuf,
    pub on: bool,
    pub run: Run<'a>,
}

pub fn place(mounts: &[Mount]) -> Result<Place, String> {
    let root = disks::over(mounts, "/");
    let root = root.ok_or_else(|| t("The disk the system is on can't be told", &[]))?;
    if PLAIN.contains(&root.kind.as_str()) {
        let (folder, btrfs) = (PathBuf::from(FOLDER), false);
        return Ok(Place { folder, btrfs });
    }
    let ours = |mount: &&Mount| {
        mount.kind == "btrfs" && mount.root == SUBVOLUME && mount.source == root.source
    };
    match mounts.iter().find(ours) {
        Some(mount) => Ok(Place {
            folder: PathBuf::from(&mount.at),
            btrfs: true,
        }),
        None => Err(t(
            "A swap file goes in @swap, which Solanum's installer makes, and it isn't here",
            &[],
        )),
    }
}

pub fn unit(path: &Path) -> String {
    let text = path.display().to_string();
    let mut name = String::new();
    for (at, byte) in text.trim_matches('/').bytes().enumerate() {
        match byte {
            b'/' => name.push('-'),
            b'.' if at > 0 => name.push('.'),
            byte if byte.is_ascii_alphanumeric() || b":_".contains(&byte) => {
                name.push(char::from(byte));
            }
            byte => name.push_str(&format!("\\x{byte:02x}")),
        }
    }
    format!("{name}.swap")
}

fn unit_text(file: &Path) -> String {
    let what = file.display().to_string().replace('%', "%%");
    format!(
        "[Unit]\nDescription=Solanum's swap file\n\n[Swap]\nWhat={what}\nPriority=10\nTimeoutSec=15min\n\n[Install]\nWantedBy=swap.target\n"
    )
}

pub fn room(size: u64, free: u64) -> Result<(), String> {
    if free.checked_sub(SPARE).is_some_and(|free| size <= free) {
        return Ok(());
    }
    let words = "A swap file of %s doesn't fit: %s is free, and 2 GiB of it stays so";
    Err(t(words, &[&sized(size), &sized(free)]))
}

pub fn fits_in_memory(name: &str, swaps: &[Swap], memory: u64) -> Result<(), String> {
    let used = swaps.iter().find(|swap| swap.name == name);
    let used = used.map_or(0, |swap| swap.used);
    let others = swaps.iter().filter(|swap| swap.name != name);
    let free: u64 = others.map(|swap| swap.size.saturating_sub(swap.used)).sum();
    if used <= memory.saturating_add(free) {
        return Ok(());
    }
    let words = "There isn't enough free memory to take back the %s in it: close some apps first";
    Err(t(words, &[&sized(used)]))
}

pub fn memory(text: &str) -> u64 {
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix("MemAvailable:"));
    let kib = line.and_then(|line| line.trim().strip_suffix("kB"));
    let kib = kib.and_then(|kib| kib.trim().parse::<u64>().ok());
    kib.unwrap_or(0) * 1024
}

pub fn free_memory() -> u64 {
    memory(&fs::read_text(Path::new(MEMORY), MOST).unwrap_or_default())
}

pub fn in_fstab(text: &str, file: &Path) -> bool {
    let file = file.display().to_string();
    let lines = text.lines().map(str::trim);
    let mut named = lines.filter(|line| !line.starts_with('#'));
    named.any(|line| line.split_whitespace().next() == Some(file.as_str()))
}

pub fn active<'a>(file: &Path, swaps: &'a [Swap]) -> Result<Option<&'a Swap>, String> {
    let own = |path: &Path| path.metadata().map(|info| (info.dev(), info.ino()));
    let name = file.display().to_string();
    if let Some(swap) = swaps.iter().find(|swap| swap.name == name) {
        return Ok(Some(swap));
    }
    let ours = match own(file) {
        Ok(ours) => ours,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(t("%s couldn't be read: %s", &[&name, &error])),
    };
    for swap in swaps.iter().filter(|swap| swap.kind == FILE) {
        match own(Path::new(&swap.name)) {
            Ok(theirs) if theirs == ours => return Ok(Some(swap)),
            Ok(_) => {}
            Err(_) => {
                let words = "Whether %s is in use can't be told: %s is swap too, and can't be read";
                return Err(t(words, &[&name, &swap.name]));
            }
        }
    }
    Ok(None)
}

fn gone(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(t("%s stays: %s", &[&path.display(), &error]))
        }
        _ => Ok(()),
    }
}

fn moved(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to).map_err(|error| t("%s stays: %s", &[&from.display(), &error]))
}

fn also(why: String, undone: Result<(), String>) -> String {
    match undone {
        Ok(()) => why,
        Err(more) => format!("{why}; {more}"),
    }
}

impl Swapper<'_> {
    pub fn file(&self) -> PathBuf {
        self.place.folder.join(NAME)
    }

    fn unit(&self) -> String {
        unit(&self.file())
    }

    fn systemctl(&self, args: &[&str]) -> Result<(), String> {
        (self.run)("systemctl", args)
    }

    fn plain(&self) -> Result<(), String> {
        let (file, before) = (self.file(), self.place.folder.join(BEFORE));
        for path in [&file, &before] {
            let info = path.symlink_metadata();
            if info.is_ok_and(|info| !info.is_file()) {
                let words = "%s isn't a plain file, so nothing changed";
                return Err(t(words, &[&path.display()]));
            }
        }
        if before.exists() && !file.exists() {
            return moved(&before, &file);
        }
        gone(&before)
    }

    fn make(&self, size: u64) -> Result<PathBuf, String> {
        let new = self.place.folder.join(NEW);
        gone(&new)?;
        let path = new.display().to_string();
        let bytes = size.to_string();
        let made = match self.place.btrfs {
            true => {
                let args = ["filesystem", "mkswapfile", "--size", &bytes, &path];
                (self.run)("btrfs", &args)
            }
            false => OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&new)
                .map_err(|error| t("%s can't be made: %s", &[&path, &error]))
                .and_then(|_| (self.run)("fallocate", &["--length", &bytes, &path]))
                .and_then(|()| (self.run)("mkswap", &[&path])),
        };
        made.map_err(|why| also(why, gone(&new)))?;
        Ok(new)
    }

    fn enabled(&self) -> Result<(), String> {
        let unit = self.unit();
        let path = self.units.join(&unit);
        let text = unit_text(&self.file());
        fs::install(&path, text.as_bytes(), 0o644)
            .map_err(|error| t("%s couldn't be changed: %s", &[&path.display(), &error]))?;
        self.systemctl(&["daemon-reload"])?;
        self.systemctl(&["enable", "--now", &unit])
    }

    fn resumed(&self) -> Result<(), String> {
        match self.on {
            true => self.systemctl(&["start", &self.unit()]),
            false => Ok(()),
        }
    }

    fn put_back(&self, kept: bool) -> Result<(), String> {
        let (file, before) = (self.file(), self.place.folder.join(BEFORE));
        gone(&file)?;
        if kept {
            moved(&before, &file)?;
        }
        if self.on {
            return self.resumed();
        }
        let _ = self.systemctl(&["disable", &self.unit()]);
        gone(&self.units.join(self.unit()))?;
        self.systemctl(&["daemon-reload"])
    }

    pub fn turn_on(&self, size: u64) -> Result<(), String> {
        self.plain()?;
        let (file, before) = (self.file(), self.place.folder.join(BEFORE));
        let new = self.make(size)?;
        if self.on {
            let stopped = self.systemctl(&["stop", &self.unit()]);
            stopped.map_err(|why| also(why, gone(&new)))?;
        }
        let kept = file.exists();
        if let Err(why) = kept.then(|| moved(&file, &before)).unwrap_or(Ok(())) {
            let why = also(why, gone(&new));
            return Err(also(why, self.resumed()));
        }
        if let Err(why) = moved(&new, &file).and_then(|()| self.enabled()) {
            let why = also(why, gone(&new));
            return Err(also(why, self.put_back(kept)));
        }
        gone(&before)
    }

    pub fn turn_off(&self) -> Result<(), String> {
        self.plain()?;
        let unit = self.unit();
        if self.on {
            self.systemctl(&["stop", &unit])?;
        }
        let path = self.units.join(&unit);
        if path.exists() {
            let disabled = self.systemctl(&["disable", &unit]);
            disabled.map_err(|why| also(why, self.resumed()))?;
            gone(&path)?;
            self.systemctl(&["daemon-reload"])?;
        }
        gone(&self.file())
    }
}

pub fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let output = Limit::secs(PATIENCE)
        .capture(program, args)
        .map_err(|error| t("%s didn't run: %s", &[&program, &error]))?;
    match output.ok() {
        true => Ok(()),
        false => Err(outside::why(program, &output)),
    }
}

fn resize(size: &str) -> Result<(), String> {
    let place = place(&disks::mounts())?;
    let file = place.folder.join(NAME);
    let fstab = fs::read_text(Path::new(FSTAB), MOST).unwrap_or_default();
    if in_fstab(&fstab, &file) {
        let words = "%s turns %s on, so change it there";
        return Err(t(words, &[&FSTAB, &file.display()]));
    }
    let name = file.display().to_string();
    let swaps = disks::swaps_told()?;
    let on = match active(&file, &swaps)? {
        Some(swap) if swap.name != name => {
            let words = "%s is in use as %s, so turn it off there first";
            return Err(t(words, &[&name, &swap.name]));
        }
        found => found.is_some(),
    };
    if on {
        fits_in_memory(&name, &swaps, free_memory())?;
    }
    let swapper = Swapper {
        units: PathBuf::from(UNITS),
        place,
        on,
        run: &run,
    };
    if size == NO {
        return swapper.turn_off();
    }
    let gib = size.parse::<u64>();
    let size = gib.map_err(|_| t("%s isn't a size for a swap file", &[&size]))? * GIB;
    let folder = &swapper.place.folder;
    std::fs::create_dir_all(folder)
        .map_err(|error| t("%s can't be made: %s", &[&folder.display(), &error]))?;
    let free = disks::room(folder).map_or(0, |room| room.free);
    room(size, free)?;
    swapper.turn_on(size)
}

pub fn change(what: &str, size: &str) -> Result<(), String> {
    let _held = lock::changing("settings").map_err(|error| error.to_string())?;
    match what {
        FILE => resize(size),
        _ => zram::change(size),
    }
}

pub fn here() -> bool {
    place(&disks::mounts()).is_ok()
}

pub fn now() -> Result<String, String> {
    let file = place(&disks::mounts())?.folder.join(NAME);
    let swaps = disks::swaps_told()?;
    let on = active(&file, &swaps).unwrap_or_default();
    let gib = on.map(|swap| swap.size.div_ceil(GIB));
    Ok(gib.map_or_else(|| NO.to_string(), |gib| gib.to_string()))
}

pub fn sizes() -> Vec<(String, String)> {
    let mut sizes: Vec<u64> = vec![2, 4, 8, 16, 32, 64];
    let now = now().ok().and_then(|now| now.parse::<u64>().ok());
    sizes.extend(now.filter(|now| !sizes.contains(now)));
    sizes.sort_unstable();
    let none = (NO.to_string(), t("None", &[]));
    let size = |gib: u64| (gib.to_string(), format!("{gib} GiB"));
    std::iter::once(none)
        .chain(sizes.into_iter().map(size))
        .collect()
}
