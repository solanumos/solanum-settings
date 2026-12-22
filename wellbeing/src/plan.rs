use std::io;

use settings_core::bedtime::{Bedtime, FILE, PACKAGE, conf};
use solanum_common::{fs, paths};

const MINUTE: u32 = 60;
const DAY: u64 = 24 * 60;
const LONGEST: u64 = 10 * 60;
const MOST: u64 = 1 << 20;

#[derive(Clone, Debug)]
pub struct Plan {
    pub counts: bool,
    pub limit: u32,
    pub breaks: u64,
    pub bedtime: Option<Bedtime>,
}

pub fn runs() -> io::Result<()> {
    let yours = paths::yours(PACKAGE).join(FILE);
    let text = match fs::read(&yours, MOST) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        read => read.unwrap_or_default(),
    };
    let folder = paths::runtime().join(PACKAGE);
    std::fs::create_dir_all(&folder)?;
    fs::write(&folder.join(FILE), &text)
}

impl Plan {
    pub fn load() -> Plan {
        let conf = conf();
        let limit = conf.number("limit", 0..=DAY).unwrap_or(0);
        Plan {
            counts: conf.yes("screen-time").unwrap_or(false),
            limit: u32::try_from(limit).unwrap_or(0) * MINUTE,
            breaks: conf.number("breaks", 0..=LONGEST).unwrap_or(0),
            bedtime: Bedtime::in_conf(&conf),
        }
    }

    pub fn idle(&self) -> bool {
        !self.counts && self.breaks == 0 && self.bedtime.is_none()
    }
}
