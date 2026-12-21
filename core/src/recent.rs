use std::io;
use std::path::Path;

use solanum_common::fs;
use solanum_common::words::t;

pub const FILE: &str = "recently-used.xbel";
const ENTRY: &str = "<bookmark ";
const MOST: u64 = 64 << 20;

pub fn count(path: &Path) -> usize {
    let text = fs::read_text(path, MOST).unwrap_or_default();
    text.matches(ENTRY).count()
}

pub fn forget(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(t("%s stays: %s", &[&path.display(), &error]))
        }
        _ => Ok(()),
    }
}
