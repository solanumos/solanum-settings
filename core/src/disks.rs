use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use solanum_common::fs;
use solanum_common::words::t;

const MOUNTS: &str = "/proc/self/mountinfo";
const SWAPS: &str = "/proc/swaps";
const MOST: u64 = 4 << 20;
const KIB: u64 = 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mount {
    pub number: String,
    pub at: String,
    pub root: String,
    pub kind: String,
    pub source: String,
    pub options: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Room {
    pub total: u64,
    pub used: u64,
    pub free: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Swap {
    pub name: String,
    pub kind: String,
    pub size: u64,
    pub used: u64,
}

fn plain(text: &str) -> String {
    let mut bytes: Vec<u8> = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        bytes.extend_from_slice(&rest.as_bytes()[..at]);
        let code = rest.get(at + 1..at + 4);
        match code.and_then(|code| u8::from_str_radix(code, 8).ok()) {
            Some(byte) => {
                bytes.push(byte);
                rest = &rest[at + 4..];
            }
            None => {
                bytes.push(b'\\');
                rest = &rest[at + 1..];
            }
        }
    }
    bytes.extend_from_slice(rest.as_bytes());
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn mounts_in(text: &str) -> Vec<Mount> {
    let mount = |line: &str| {
        let (first, last) = line.split_once(" - ")?;
        let first: Vec<&str> = first.split(' ').collect();
        let last: Vec<&str> = last.split(' ').collect();
        Some(Mount {
            number: first.get(2)?.to_string(),
            root: plain(first.get(3)?),
            at: plain(first.get(4)?),
            kind: last.first()?.to_string(),
            source: plain(last.get(1)?),
            options: last.get(2)?.to_string(),
        })
    };
    text.lines().filter_map(mount).collect()
}

pub fn mounts() -> Vec<Mount> {
    mounts_in(&fs::read_text(Path::new(MOUNTS), MOST).unwrap_or_default())
}

pub fn over<'a>(mounts: &'a [Mount], path: &str) -> Option<&'a Mount> {
    let holds = |mount: &&Mount| {
        let rest = path.strip_prefix(mount.at.trim_end_matches('/'));
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let mut best: Option<&Mount> = None;
    for mount in mounts.iter().filter(holds) {
        if best.is_none_or(|best| mount.at.len() >= best.at.len()) {
            best = Some(mount);
        }
    }
    best
}

pub fn room(path: &Path) -> Option<Room> {
    let name = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut space: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(name.as_ptr(), &mut space) } != 0 || space.f_blocks == 0 {
        return None;
    }
    let bytes = |blocks: u64| blocks.saturating_mul(space.f_frsize);
    Some(Room {
        total: bytes(space.f_blocks),
        used: bytes(space.f_blocks.saturating_sub(space.f_bfree)),
        free: bytes(space.f_bavail),
    })
}

pub fn swaps_in(text: &str) -> Vec<Swap> {
    let swap = |line: &str| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let number = |at: usize| fields.get(at)?.parse::<u64>().ok();
        Some(Swap {
            name: plain(fields.first()?),
            kind: fields.get(1)?.to_string(),
            size: number(2)? * KIB,
            used: number(3)? * KIB,
        })
    };
    text.lines().skip(1).filter_map(swap).collect()
}

pub fn swaps_told() -> Result<Vec<Swap>, String> {
    match fs::read_text(Path::new(SWAPS), MOST) {
        Ok(text) => Ok(swaps_in(&text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(t("%s couldn't be read: %s", &[&SWAPS, &error])),
    }
}

pub fn swaps() -> Vec<Swap> {
    swaps_told().unwrap_or_default()
}
