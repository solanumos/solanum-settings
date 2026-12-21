use std::path::{Path, PathBuf};

use solanum_common::run::Limit;
use solanum_common::words::t;

const PROGRAM: &str = "dpkg-query";
const OURS: &str = "solanum*";
const DOCS: &str = "/usr/share/doc";
const COPYRIGHT: &str = "copyright";
const LISTED: usize = 32 << 20;
const PATIENCE: u64 = 60;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub words: String,
}

fn asked(args: &[&str]) -> Result<String, String> {
    let output = Limit::secs(PATIENCE)
        .most(LISTED)
        .english()
        .capture(PROGRAM, args)
        .map_err(|error| t("%s didn't run: %s", &[&PROGRAM, &error]))?;
    match output.timed_out || output.cut_short {
        true => Err(t("%s took too long", &[&PROGRAM])),
        false => Ok(output.text()),
    }
}

pub fn packages_in(listed: &str) -> Vec<Package> {
    let package = |line: &str| {
        let mut fields = line.split('\t');
        let installed = fields.next()?.starts_with("ii");
        let package = Package {
            name: fields.next()?.to_string(),
            version: fields.next()?.to_string(),
            words: fields.next()?.to_string(),
        };
        installed.then_some(package)
    };
    let mut found: Vec<Package> = listed.lines().filter_map(package).collect();
    found.sort_by(|one, two| one.name.cmp(&two.name));
    found
}

pub fn packages() -> Result<Vec<Package>, String> {
    let format = "${db:Status-Abbrev}\t${Package}\t${Version}\t${binary:Summary}\n";
    Ok(packages_in(&asked(&["-W", "-f", format, OURS])?))
}

fn folder(package: &str) -> PathBuf {
    Path::new(DOCS).join(package)
}

pub fn copyright(package: &str) -> Option<PathBuf> {
    let plain = !package.is_empty() && !package.contains('/') && !package.starts_with('.');
    let path = folder(package).join(COPYRIGHT);
    (plain && path.is_file()).then_some(path)
}
