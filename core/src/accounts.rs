use std::error::Error;
use std::fs::{OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, fchown};
use std::path::Path;

use solanum_common::events::{self, Answer, Ending, Event, Kind};
use solanum_common::lock;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::people::{self, Computer, chosen};
use crate::{clock, disks, outside, picture};

const PATIENCE: u64 = 5 * 60;
const DAY: i64 = 24 * 60 * 60;
const YOURS: u32 = 0o700;

type Done = Result<(), Box<dyn Error>>;

fn run(program: &str, args: &[&str], input: Option<&str>) -> Result<(), String> {
    let mut limit = Limit::secs(PATIENCE).english();
    if let Some(input) = input {
        limit = limit.feed(input);
    }
    let output = limit
        .capture(program, args)
        .map_err(|error| t("%s didn't run: %s", &[&program, &error]))?;
    match output.ok() {
        true => Ok(()),
        false => Err(outside::why(program, &output)),
    }
}

fn shut(folder: &Path) -> io::Result<()> {
    let folder = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(folder)?;
    fchown(&folder, Some(0), Some(0))?;
    folder.set_permissions(Permissions::from_mode(YOURS))
}

fn here<'a>() -> Computer<'a> {
    Computer {
        root: Path::new("/"),
        run: &run,
        shut: &shut,
        mounts: disks::mounts(),
        today: clock::now() / DAY,
    }
}

fn asked(kind: Kind, words: &str) -> Option<String> {
    match events::ask(&Event::new(kind, words)) {
        Answer::Given(text) => Some(text),
        Answer::Stopped => None,
    }
}

fn say(kind: Kind, words: &str) {
    events::send(&Event::new(kind, words));
}

fn stopped() -> Box<dyn Error> {
    say(Kind::Skip, &t("Stopped, so nothing changed", &[]));
    let ending = Ending {
        code: Some(1),
        stopped: true,
        ..Ending::default()
    };
    ending.into()
}

fn password_for(login: &str) -> Result<String, Box<dyn Error>> {
    let ask = |words: &str| asked(Kind::Password, words);
    chosen(login, &ask).ok_or_else(stopped)
}

pub fn add(login: &str, kind: &str, name: &str) -> Done {
    people::login_ok(login)?;
    let password = password_for(login)?;
    let _held = lock::changing("settings")?;
    here().add(login, kind, name, &password)?;
    say(Kind::Ok, &t("%s can log in now", &[&login]));
    Ok(())
}

pub fn password(login: &str) -> Done {
    here().book()?.person(login)?;
    let password = password_for(login)?;
    let _held = lock::changing("settings")?;
    here().password(login, &password)?;
    say(Kind::Ok, &t("%s has a new password", &[&login]));
    Ok(())
}

pub fn admin(caller: &str, login: &str, on: &str) -> Done {
    let _held = lock::changing("settings")?;
    here().admin(caller, login, on)?;
    let words = "%s: it takes effect when they next log in";
    say(Kind::Ok, &t(words, &[&login]));
    Ok(())
}

pub fn remove(caller: &str, login: &str, files: &str) -> Done {
    let _held = lock::changing("settings")?;
    let problems = here().remove(caller, login, files)?;
    for problem in &problems {
        say(Kind::Warn, problem);
    }
    let words = match files {
        people::DELETE => "%s is removed, and their files with them",
        _ => "%s is removed; their files stay in /home, where only an administrator opens them",
    };
    say(Kind::Ok, &t(words, &[&login]));
    Ok(())
}

pub fn change_picture(caller: &str, on: &str) -> Done {
    here().book()?.person(caller)?;
    let folder = Path::new(picture::ICONS);
    if on != crate::values::YES {
        return Ok(picture::forget(folder, caller)?);
    }
    let words = t("The picture, piece by piece", &[]);
    let pixels = picture::joined(|| asked(Kind::Input, &words))?;
    Ok(picture::keep(folder, caller, &pixels)?)
}
