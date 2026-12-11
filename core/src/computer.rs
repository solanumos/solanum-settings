use std::io::{self, Read};
use std::path::Path;

use solanum_common::fs;
use solanum_common::words::t;

pub const ZONES: &str = "/usr/share/zoneinfo";
pub const LOCALTIME: &str = "/etc/localtime";
pub const TIMEZONE: &str = "/etc/timezone";
pub const ZONE: &str = "[A-Za-z0-9_+-]+(/[A-Za-z0-9_+-]+){0,2}";

pub fn zone() -> Result<String, String> {
    let target = std::fs::read_link(LOCALTIME)
        .map_err(|error| t("The time zone can't be read: %s", &[&error]))?;
    let target = target.to_string_lossy();
    match target.split_once("zoneinfo/") {
        Some((_, zone)) => Ok(zone.to_string()),
        None => Err(t("%s doesn't name a time zone", &[&LOCALTIME])),
    }
}

pub fn zone_ok(zone: &str) -> Result<(), String> {
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_+-".contains(&byte))
    };
    let mut start = [0; 4];
    let tzif = zone.split('/').all(plain)
        && std::fs::File::open(Path::new(ZONES).join(zone))
            .and_then(|mut file| file.read_exact(&mut start))
            .is_ok()
        && &start == b"TZif";
    if tzif {
        Ok(())
    } else {
        Err(t("%s isn't a time zone", &[&zone]))
    }
}

pub fn write_zone(zone: &str) -> Result<(), String> {
    zone_ok(zone)?;
    let failed = |error: io::Error| t("The time zone couldn't be changed: %s", &[&error]);
    fs::link(&Path::new(ZONES).join(zone), Path::new(LOCALTIME)).map_err(failed)?;
    if Path::new(TIMEZONE).is_file() {
        fs::install(Path::new(TIMEZONE), format!("{zone}\n").as_bytes(), 0o644).map_err(failed)?;
    }
    Ok(())
}
