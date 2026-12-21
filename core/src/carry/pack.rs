use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use solanum_common::words::t;
use tar::{Archive, Builder, Entry, EntryType, Header};

use super::find::{Found, Kept, secret_name, secret_text, shipped, text, within};
use super::runs::unseen;

const FORMAT: u32 = 1;
const ABOUT: &str = "solanum-settings/about.json";
const FILES: &str = "solanum-settings/files/";
const LARGEST: u64 = 2 << 30;
const NOTE: u64 = 1 << 20;
const MANY: usize = 20_000;
const LONGEST: usize = 255;
const NAMED: usize = 200;
const THEME: usize = 64;
const DEEPEST: usize = 17;
const PLAIN: u32 = 0o644;
const MODE: u32 = 0o755;
const YOURS: u32 = 0o600;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct About {
    pub solanum: u32,
    pub at: i64,
    #[serde(default)]
    pub system: String,
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub look: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Carried {
    pub about: About,
    pub kept: BTreeMap<String, Kept>,
    pub left: BTreeSet<String>,
}

pub type Stopped<'a> = &'a dyn Fn() -> bool;

struct Watched<'a, R> {
    from: R,
    stopped: Stopped<'a>,
}

impl<R: Read> Read for Watched<'_, R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        match (self.stopped)() {
            true => Err(io::Error::other(t("Stopped", &[]))),
            false => self.from.read(into),
        }
    }
}

fn failed(error: io::Error) -> String {
    error.to_string()
}

fn header(kind: EntryType, size: u64, mode: u32) -> Header {
    let mut header = Header::new_gnu();
    header.set_entry_type(kind);
    header.set_size(size);
    header.set_mode(mode);
    header
}

fn packed(
    root: &Path,
    found: &Found,
    about: &About,
    into: File,
    stopped: Stopped,
) -> Result<(), String> {
    let mut into = Builder::new(into);
    let about = About {
        solanum: FORMAT,
        ..about.clone()
    };
    let note = serde_json::to_vec_pretty(&about).map_err(|error| error.to_string())?;
    let mut first = header(EntryType::Regular, note.len() as u64, PLAIN);
    into.append_data(&mut first, ABOUT, note.as_slice())
        .map_err(failed)?;
    let mut whole = 0;
    for (rel, kept) in &found.kept {
        if stopped() {
            return Err(t("Stopped", &[]));
        }
        let name = format!("{FILES}{rel}");
        match kept {
            Kept::Link(target) => {
                let mut header = header(EntryType::Symlink, 0, 0o777);
                into.append_link(&mut header, name, target)
                    .map_err(failed)?;
            }
            Kept::File(mode) => {
                let text = text(&root.join(rel)).filter(|text| !secret_text(text));
                let changed = || t("%s changed meanwhile, so try again", &[rel]);
                let text = text.ok_or_else(changed)?;
                let size = text.len() as u64;
                whole += size;
                if whole > LARGEST {
                    return Err(t(
                        "your settings are bigger than %d GB",
                        &[&(LARGEST >> 30)],
                    ));
                }
                let mut header = header(EntryType::Regular, size, *mode);
                into.append_data(&mut header, name, text.as_bytes())
                    .map_err(failed)?;
            }
        }
    }
    let mut file = into.into_inner().map_err(failed)?;
    file.flush().and_then(|()| file.sync_all()).map_err(failed)
}

pub fn write(
    root: &Path,
    found: &Found,
    about: &About,
    to: &Path,
    stopped: Stopped,
) -> Result<(), String> {
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(YOURS)
        .open(to)
        .map_err(failed)
        .and_then(|file| {
            packed(root, found, about, file, stopped).inspect_err(|_| {
                let _ = std::fs::remove_file(to);
            })
        });
    written.map_err(|why| t("%s can't be written: %s", &[&to.display(), &why]))
}

fn strange() -> String {
    t("it isn't a file of settings that Solanum saved", &[])
}

fn plain(rel: &str) -> bool {
    let part = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part.len() <= LONGEST
            && !part.contains(unseen)
    };
    rel.split('/').all(part) && rel.split('/').count() <= DEEPEST
}

fn named(entry: &Entry<impl Read>) -> Result<String, String> {
    let path = entry.path().map_err(|_| strange())?;
    path.to_str().map(str::to_string).ok_or_else(strange)
}

fn theme_named(name: &str) -> bool {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte);
    name.len() <= THEME && !name.starts_with(['-', '.']) && name.bytes().all(plain)
}

fn note(entry: &mut Entry<impl Read>) -> Result<About, String> {
    if named(entry)? != ABOUT || !entry.header().entry_type().is_file() || entry.size() > NOTE {
        return Err(strange());
    }
    let mut text = Vec::new();
    entry.read_to_end(&mut text).map_err(|_| strange())?;
    let mut about: About = serde_json::from_slice(&text).map_err(|_| strange())?;
    about.system.retain(|letter| !unseen(letter));
    about.system = about.system.chars().take(NAMED).collect();
    if !theme_named(&about.theme) {
        about.theme.clear();
    }
    match about.solanum {
        FORMAT => Ok(about),
        newer if newer > FORMAT => Err(t("it was saved by a newer Solanum", &[])),
        _ => Err(strange()),
    }
}

fn copied(entry: &mut Entry<impl Read>, to: &Path, rel: &str) -> Result<u32, String> {
    let size = entry.size();
    let mode = entry.header().mode().unwrap_or(PLAIN) & MODE | YOURS;
    let twice = |error: io::Error| match error.kind() {
        io::ErrorKind::AlreadyExists => t("it holds %s twice", &[&rel]),
        _ => failed(error),
    };
    to.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .map_err(twice)?;
    let mut file = File::create_new(to).map_err(twice)?;
    if io::copy(entry, &mut file).map_err(|_| strange())? != size {
        return Err(t("it ends in the middle of %s", &[&rel]));
    }
    file.set_permissions(Permissions::from_mode(mode))
        .and_then(|()| file.sync_all())
        .map_err(failed)?;
    Ok(mode)
}

struct Taking<'a> {
    into: &'a Path,
    stays: &'a [String],
    carried: Carried,
    links: BTreeMap<String, PathBuf>,
}

impl Taking<'_> {
    fn take(&mut self, entry: &mut Entry<impl Read>) -> Result<(), String> {
        if entry.header().entry_type().is_dir() {
            return Ok(());
        }
        let name = named(entry)?;
        let rel = name.strip_prefix(FILES).filter(|rel| plain(rel));
        let odd = || {
            t(
                "it holds %s, which can't be a setting",
                &[&name.escape_debug()],
            )
        };
        let rel = rel.ok_or_else(odd)?.to_string();
        let kind = entry.header().entry_type();
        if self.stays.iter().any(|stay| within(&rel, stay)) || secret_name(&rel) {
            self.carried.left.insert(rel);
            return Ok(());
        }
        if kind.is_symlink() {
            let target = entry.link_name().ok().flatten();
            let target = target.map(|target| target.into_owned());
            let target = target.filter(|target| shipped(target)).ok_or_else(odd)?;
            let twice = self.carried.kept.contains_key(&rel);
            if twice || self.links.insert(rel.clone(), target).is_some() {
                return Err(t("it holds %s twice", &[&rel]));
            }
            return Ok(());
        }
        if !kind.is_file() || self.links.contains_key(&rel) {
            return Err(odd());
        }
        let mode = copied(entry, &self.into.join(&rel), &rel)?;
        self.carried.kept.insert(rel, Kept::File(mode));
        Ok(())
    }

    fn link(&mut self) -> Result<(), String> {
        for (rel, target) in std::mem::take(&mut self.links) {
            let to = self.into.join(&rel);
            to.parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| symlink(&target, &to))
                .map_err(|error| format!("{rel}: {error}"))?;
            self.carried.kept.insert(rel, Kept::Link(target));
        }
        Ok(())
    }
}

fn taken(from: &Path, into: &Path, stays: &[String], stopped: Stopped) -> Result<Carried, String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(from)
        .map_err(failed)?;
    let info = file.metadata().map_err(failed)?;
    if !info.is_file() || info.len() > LARGEST + (LARGEST >> 3) {
        return Err(strange());
    }
    let from = file.take(info.len());
    let mut archive = Archive::new(Watched { from, stopped });
    let mut entries = archive.entries().map_err(|_| strange())?;
    let mut first = entries.next().and_then(Result::ok).ok_or_else(strange)?;
    let mut taking = Taking {
        into,
        stays,
        carried: Carried {
            about: note(&mut first)?,
            ..Carried::default()
        },
        links: BTreeMap::new(),
    };
    for (at, entry) in entries.enumerate() {
        if at >= MANY {
            return Err(t("it holds more than %d files", &[&MANY]));
        }
        taking.take(&mut entry.map_err(|_| strange())?)?;
    }
    taking.link()?;
    Ok(taking.carried)
}

pub fn read(
    from: &Path,
    into: &Path,
    stays: &[String],
    stopped: Stopped,
) -> Result<Carried, String> {
    let taken = taken(from, into, stays, stopped);
    taken.map_err(|why| t("%s can't be loaded: %s", &[&from.display(), &why]))
}
