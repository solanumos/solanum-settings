use std::path::Path;

use solanum_common::paths;

use crate::disks::{self, Mount};
use crate::parts::read;

const BLOCKS: &str = "/sys/class/block";
const CRYPT: &str = "CRYPT-";
const DEEPEST: usize = 8;

pub fn sealed(blocks: &Path, name: &str, depth: usize) -> bool {
    let block = blocks.join(name);
    if read(&block.join("dm/uuid")).starts_with(CRYPT) {
        return true;
    }
    let under = std::fs::read_dir(block.join("slaves"));
    let under: Vec<_> = under.into_iter().flatten().flatten().collect();
    let all = |entry: &std::fs::DirEntry| {
        sealed(
            blocks,
            &entry.file_name().to_string_lossy(),
            depth.saturating_sub(1),
        )
    };
    depth > 0 && !under.is_empty() && under.iter().all(all)
}

fn on_sealed(mounts: &[Mount], path: &str) -> bool {
    let source = disks::over(mounts, path).map(|mount| mount.source.as_str());
    let device = source.and_then(|source| Path::new(source).canonicalize().ok());
    let name = device.as_deref().and_then(Path::file_name);
    name.is_some_and(|name| sealed(Path::new(BLOCKS), &name.to_string_lossy(), DEEPEST))
}

pub fn start() -> bool {
    on_sealed(&disks::mounts(), "/")
}

pub fn yours() -> bool {
    let mounts = disks::mounts();
    let home = paths::home();
    on_sealed(&mounts, "/") && on_sealed(&mounts, &home.to_string_lossy())
}
