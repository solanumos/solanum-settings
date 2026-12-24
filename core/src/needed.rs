use std::collections::BTreeSet;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};

use solanum_common::words::t;

use crate::disks::{self, Mount, Swap};
use crate::parts::read;

const SYS: &str = "/sys";
const DEVICES: &str = "/dev/";
const PLUGGED: [&str; 3] = ["/media/", "/run/media/", "/mnt/"];
const ANONYMOUS: &str = "0:";
const FUSE: &str = "fuse";
const PARTITION: &str = "partition";

pub type Numbers = BTreeSet<String>;

pub struct Kernel<'a> {
    pub mounts: Vec<Mount>,
    pub swaps: Vec<Swap>,
    pub sys: &'a Path,
    pub number: &'a dyn Fn(&str) -> Option<String>,
}

fn untold() -> String {
    let words = "What this computer runs from can't be told, so every drive stays";
    t(words, &[])
}

pub fn plugged(mount: &str) -> bool {
    PLUGGED.iter().any(|folder| mount.starts_with(folder))
}

pub fn numbered(device: u64) -> String {
    let (major, minor) = unsafe { (libc::major(device), libc::minor(device)) };
    format!("{major}:{minor}")
}

fn inside(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}

fn numbers_in(folder: &Path) -> Vec<String> {
    let numbers = inside(folder).into_iter();
    let numbers = numbers.map(|block| read(&block.join("dev")));
    numbers.filter(|number| !number.is_empty()).collect()
}

fn at(sys: &Path, number: &str) -> Option<PathBuf> {
    sys.join("dev/block").join(number).canonicalize().ok()
}

fn whole(block: &Path) -> Option<&Path> {
    let part = block.join(PARTITION).exists();
    part.then(|| block.parent()).flatten()
}

impl Kernel<'_> {
    fn under_mount(&self, mount: &Mount) -> Result<Option<String>, String> {
        if !mount.number.starts_with(ANONYMOUS) {
            return Ok(Some(mount.number.clone()));
        }
        if !mount.source.starts_with(DEVICES) {
            return Ok(None);
        }
        match (self.number)(&mount.source) {
            None if !mount.kind.starts_with(FUSE) => Err(untold()),
            number => Ok(number),
        }
    }

    fn under_file(&self, path: &str) -> Result<Option<String>, String> {
        let mount = disks::over(&self.mounts, path);
        self.under_mount(mount.ok_or_else(untold)?)
    }

    fn under_swap(&self, swap: &Swap) -> Result<Option<String>, String> {
        match swap.kind.as_str() {
            PARTITION => (self.number)(&swap.name).map(Some).ok_or_else(untold),
            _ => self.under_file(&swap.name),
        }
    }

    fn beside(&self, number: &str) -> Vec<String> {
        let pools = inside(&self.sys.join("fs/btrfs")).into_iter();
        let pools = pools.map(|pool| numbers_in(&pool.join("devices")));
        let ours = pools.filter(|pool| pool.iter().any(|own| own == number));
        ours.flatten().collect()
    }

    fn under(&self, number: &str) -> Result<Vec<String>, String> {
        let block = at(self.sys, number).ok_or_else(untold)?;
        let mut found = numbers_in(&block.join("slaves"));
        found.extend(self.beside(number));
        found.extend(whole(&block).map(|disk| read(&disk.join("dev"))));
        let file = read(&block.join("loop/backing_file"));
        if file.starts_with('/') {
            found.extend(self.under_file(&file)?);
        }
        let spill = read(&block.join("backing_dev"));
        if spill.starts_with('/') {
            found.push((self.number)(&spill).ok_or_else(untold)?);
        }
        Ok(found)
    }

    pub fn needs(&self) -> Result<Numbers, String> {
        disks::over(&self.mounts, "/").ok_or_else(untold)?;
        let mut left = Vec::new();
        for mount in self.mounts.iter().filter(|mount| !plugged(&mount.at)) {
            left.extend(self.under_mount(mount)?);
        }
        for swap in &self.swaps {
            left.extend(self.under_swap(swap)?);
        }
        let mut found = Numbers::new();
        while let Some(number) = left.pop() {
            if found.insert(number.clone()) {
                left.extend(self.under(&number)?);
            }
        }
        Ok(found)
    }
}

fn number(path: &str) -> Option<String> {
    let info = std::fs::metadata(path).ok();
    let block = info.filter(|info| info.file_type().is_block_device());
    if let Some(block) = block {
        return Some(numbered(block.rdev()));
    }
    let name = path.strip_prefix(DEVICES).filter(|name| !name.is_empty())?;
    let known = read(&Path::new(SYS).join("class/block").join(name).join("dev"));
    Some(known).filter(|number| !number.is_empty())
}

pub fn now() -> Result<Numbers, String> {
    let kernel = Kernel {
        mounts: disks::mounts(),
        swaps: disks::swaps_told()?,
        sys: Path::new(SYS),
        number: &number,
    };
    kernel.needs()
}

pub fn plugged_in_at(sys: &Path, number: &str) -> Option<String> {
    let block = at(sys, number)?;
    let disk = whole(&block).unwrap_or(&block);
    Some(read(&disk.join("diskseq"))).filter(|order| !order.is_empty())
}

pub fn order(number: &str) -> Option<String> {
    plugged_in_at(Path::new(SYS), number)
}
