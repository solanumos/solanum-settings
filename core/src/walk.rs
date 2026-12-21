use std::collections::HashSet;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const BLOCK: u64 = 512;
const DEPTH: usize = 128;
const OFTEN: u64 = 1024;

pub struct Walk<'a> {
    until: Option<Instant>,
    stop: &'a dyn Fn() -> bool,
    seen: HashSet<(u64, u64)>,
    steps: u64,
    pub cut: bool,
}

pub struct With<'a> {
    pub skip: &'a [PathBuf],
    pub each: &'a mut dyn FnMut(&Path, &Metadata),
}

impl<'a> Walk<'a> {
    pub fn new(stop: &'a dyn Fn() -> bool, within: Option<Duration>) -> Walk<'a> {
        Walk {
            until: within.map(|within| Instant::now() + within),
            stop,
            seen: HashSet::new(),
            steps: 0,
            cut: false,
        }
    }

    fn late(&mut self) -> bool {
        let over = self.until.is_some_and(|until| Instant::now() >= until);
        self.cut |= over || (self.stop)();
        self.cut
    }

    fn weigh(&mut self, info: &Metadata) -> u64 {
        if !info.is_dir() && info.nlink() > 1 && !self.seen.insert((info.dev(), info.ino())) {
            return 0;
        }
        info.blocks() * BLOCK
    }

    fn inside(&mut self, folder: &Path, device: u64, depth: usize, with: &mut With) -> u64 {
        if depth == 0 || self.late() {
            return 0;
        }
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut total = 0;
        for entry in entries {
            let Ok(info) = entry.metadata() else {
                continue;
            };
            self.steps += 1;
            if self.steps % OFTEN == 0 {
                self.late();
            }
            let path = entry.path();
            if self.cut || with.skip.contains(&path) || (info.is_dir() && info.dev() != device) {
                continue;
            }
            total += self.weigh(&info);
            (with.each)(&path, &info);
            if info.is_dir() {
                total += self.inside(&path, device, depth - 1, with);
            }
        }
        total
    }

    pub fn with(&mut self, path: &Path, with: &mut With) -> u64 {
        let Ok(info) = path.symlink_metadata() else {
            return 0;
        };
        if with.skip.iter().any(|skipped| skipped == path) || self.late() {
            return 0;
        }
        let own = self.weigh(&info);
        (with.each)(path, &info);
        match info.is_dir() {
            true => own + self.inside(path, info.dev(), DEPTH, with),
            false => own,
        }
    }

    pub fn size(&mut self, path: &Path) -> u64 {
        self.with(
            path,
            &mut With {
                skip: &[],
                each: &mut |_, _| {},
            },
        )
    }

    pub fn within(&mut self, folder: &Path) -> u64 {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        entries.map(|entry| self.size(&entry.path())).sum()
    }
}

pub fn never() -> bool {
    false
}

pub fn sized(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["kB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1000.0;
    let mut at = 0;
    while value >= 999.95 && at < UNITS.len() - 1 {
        value /= 1000.0;
        at += 1;
    }
    format!("{value:.1} {}", UNITS[at])
}
