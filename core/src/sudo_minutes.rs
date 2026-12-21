use std::fs::DirBuilder;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::lock;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;

pub const VERB: &str = "sudo-minutes";
pub const MINUTES: &str = "0|5|15|30|60";
pub const RECORD: &str = "/etc/solanum/sudo-minutes";
pub const LINE: &str = "/etc/sudoers.d/solanum-minutes";
const DRAFTS: &str = "/run/solanum-sudoers";
const PROGRAM: &str = "/usr/sbin/visudo";
const USUAL: &str = "15";
const KNOWN: [(&str, &str); 5] = [
    ("0", "Every time"),
    ("5", "After 5 minutes"),
    (USUAL, "After 15 minutes"),
    ("30", "After half an hour"),
    ("60", "After an hour"),
];
const YOURS: u32 = 0o700;
const ROOTS: u32 = 0o440;
const PLAIN: u32 = 0o644;
const MOST: u64 = 4096;
const PATIENCE: u64 = 30;

pub fn here() -> bool {
    Path::new(PROGRAM).exists()
}

pub fn choices() -> Vec<(String, String)> {
    let pair = |(minutes, words): (&str, &str)| (minutes.to_string(), t(words, &[]));
    KNOWN.map(pair).to_vec()
}

pub fn line(record: &str) -> Option<String> {
    let minutes = record.trim();
    let known = KNOWN.iter().any(|(known, _)| *known == minutes);
    known.then(|| format!("Defaults timestamp_timeout={minutes}\n"))
}

pub fn now() -> Result<String, String> {
    match fs::read_text(Path::new(RECORD), MOST) {
        Ok(text) if line(&text).is_some() => Ok(text.trim().to_string()),
        Ok(_) => Err(t("%s holds something else", &[&RECORD])),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(USUAL.to_string()),
        Err(error) => Err(t("%s couldn't be read: %s", &[&RECORD, &error])),
    }
}

pub struct Sudo<'a> {
    pub root: &'a Path,
    pub check: &'a dyn Fn(Option<&Path>) -> Result<(), String>,
}

type Kept = Option<Vec<u8>>;

impl Sudo<'_> {
    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    fn read(&self, path: &str) -> Result<Kept, String> {
        match fs::read(&self.at(path), MOST) {
            Ok(data) => Ok(Some(data)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(t("%s couldn't be read: %s", &[&path, &error])),
        }
    }

    fn write(&self, path: &str, data: Option<&[u8]>, mode: u32) -> Result<(), String> {
        let file = self.at(path);
        let done = match data {
            Some(data) => file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| fs::install(&file, data, mode)),
            None => match std::fs::remove_file(&file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        };
        done.map_err(|error| t("%s couldn't be changed: %s", &[&path, &error]))
    }

    fn tried(&self, line: &str) -> Result<(), String> {
        let folder = self.at(DRAFTS);
        let failed = |error: io::Error| t("%s couldn't be made: %s", &[&folder.display(), &error]);
        let _ = std::fs::remove_dir_all(&folder);
        DirBuilder::new()
            .recursive(true)
            .mode(YOURS)
            .create(&folder)
            .map_err(failed)?;
        let draft = folder.join("draft");
        let done = fs::install(&draft, line.as_bytes(), ROOTS)
            .map_err(failed)
            .and_then(|()| (self.check)(Some(&draft)));
        let _ = std::fs::remove_dir_all(&folder);
        done
    }

    fn land(&self, minutes: &str) -> Result<(), String> {
        if minutes == USUAL {
            self.write(LINE, None, ROOTS)?;
            return self.write(RECORD, None, PLAIN);
        }
        self.write(RECORD, Some(format!("{minutes}\n").as_bytes()), PLAIN)?;
        let record = self.read(RECORD)?.unwrap_or_default();
        let odd = || t("%s isn't a time sudo waits here", &[&minutes]);
        let line = line(&String::from_utf8_lossy(&record)).ok_or_else(odd)?;
        self.tried(&line)?;
        self.write(LINE, Some(line.as_bytes()), ROOTS)?;
        (self.check)(None)
    }

    pub fn set(&self, minutes: &str) -> Result<(), String> {
        if line(minutes).is_none() {
            return Err(t("%s isn't a time sudo waits here", &[&minutes]));
        }
        let before = [(RECORD, PLAIN), (LINE, ROOTS)];
        let kept = [self.read(RECORD)?, self.read(LINE)?];
        self.land(minutes).map_err(|why| {
            let back = before.iter().zip(&kept).map(|((path, mode), data)| {
                let undone = self.write(path, data.as_deref(), *mode);
                undone.err()
            });
            let more: Vec<String> = back.flatten().collect();
            [vec![why], more].concat().join("; ")
        })
    }
}

fn check(file: Option<&Path>) -> Result<(), String> {
    let mut args = vec!["--check".to_string()];
    args.extend(file.map(|file| format!("--file={}", file.display())));
    let output = Limit::secs(PATIENCE)
        .capture(PROGRAM, &args)
        .map_err(|error| t("%s didn't run: %s", &[&"visudo", &error]))?;
    match output.ok() {
        true => Ok(()),
        false => Err(t(
            "visudo refused it, so nothing changed: %s",
            &[&outside::why("visudo", &output)],
        )),
    }
}

pub fn change(minutes: &str) -> Result<(), String> {
    let _held = lock::changing("settings").map_err(|error| error.to_string())?;
    let sudo = Sudo {
        root: Path::new("/"),
        check: &check,
    };
    sudo.set(minutes)
}
