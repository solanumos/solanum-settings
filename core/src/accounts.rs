use std::error::Error;
use std::fs::{OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, fchown};
use std::path::Path;

use solanum_common::events::{self, Answer, Ending, Event, Kind};
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::folders::{self, Folders, Share};
use crate::people::{self, Computer, Person, chosen};
use crate::values::YES;
use crate::{clock, disks, firewall, outside, picture, turn, u2f};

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

pub fn stopped() -> Box<dyn Error> {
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
    drop(turn::mine()?);
    let password = password_for(login)?;
    let _held = turn::mine()?;
    here().add(login, kind, name, &password)?;
    say(Kind::Ok, &t("%s can log in now", &[&login]));
    Ok(())
}

pub fn password(login: &str) -> Done {
    here().book()?.person(login)?;
    drop(turn::mine()?);
    let password = password_for(login)?;
    let _held = turn::mine()?;
    here().password(login, &password)?;
    let words = "What %s's apps saved still opens with the old password. Passwords and keys can change that";
    say(Kind::Warn, &t(words, &[&login]));
    say(Kind::Ok, &t("%s has a new password", &[&login]));
    Ok(())
}

pub fn admin(caller: &str, login: &str, on: &str) -> Done {
    let _held = turn::mine()?;
    here().admin(caller, login, on)?;
    let words = "%s: it takes effect when they next log in";
    say(Kind::Ok, &t(words, &[&login]));
    Ok(())
}

pub fn removed(
    computer: &Computer,
    shares: &Folders,
    caller: &str,
    login: &str,
    files: &str,
) -> Result<Vec<String>, String> {
    computer.may_remove(caller, login, files)?;
    shares.forget(login).map_err(|why| {
        let words = "%s isn't removed, because what they share has to go first and didn't: %s";
        t(words, &[&login, &why])
    })?;
    computer.remove(caller, login, files).map_err(|why| {
        let words = "%s isn't removed, though nothing of theirs is shared any more: %s";
        t(words, &[&login, &why])
    })
}

pub fn remove(caller: &str, login: &str, files: &str) -> Done {
    let _held = turn::mine()?;
    let problems = removed(&here(), &shares(), caller, login, files)?;
    for problem in &problems {
        say(Kind::Warn, problem);
    }
    let words = match (problems.is_empty(), files) {
        (false, _) => "%s is removed, but not everything of theirs: see above",
        (true, people::DELETE) => "%s is removed, and their files with them",
        (true, _) => "%s is removed, and an administrator can still open their files",
    };
    say(Kind::Ok, &t(words, &[&login]));
    Ok(())
}

pub fn add_key(caller: &str, key: &str) -> Done {
    let _held = turn::mine()?;
    here().book()?.person(caller)?;
    Ok(u2f::add_to(Path::new(u2f::FILE), caller, key)?)
}

pub fn remove_keys(caller: &str) -> Done {
    let _held = turn::mine()?;
    here().book()?.person(caller)?;
    Ok(u2f::remove_from(Path::new(u2f::FILE), caller)?)
}

pub fn change_picture(caller: &str, on: &str) -> Done {
    here().book()?.person(caller)?;
    let folder = Path::new(picture::ICONS);
    if on != YES {
        return Ok(picture::forget(folder, caller)?);
    }
    let words = t("The picture, piece by piece", &[]);
    let pixels = picture::joined(|| asked(Kind::Input, &words))?;
    Ok(picture::keep(folder, caller, &pixels)?)
}

fn shares<'a>() -> Folders<'a> {
    Folders {
        root: Path::new("/"),
        run: &run,
        trust: &|ports| firewall::trust(folders::TRUSTED, ports),
        guarded: firewall::on().is_ok_and(|on| on == YES),
    }
}

fn share(person: &Person, words: &[String]) -> Done {
    let [name, path, how] = words else {
        return Err(t("A folder has a name, a place and who may change it", &[]).into());
    };
    let share = Share {
        name: name.clone(),
        path: path.clone(),
        write: how == folders::WRITE,
        ..Share::default()
    };
    shares().fits(person, &share)?;
    drop(turn::mine()?);
    let password = match shares().known(&person.login) {
        true => None,
        false => Some(password_for(&t("opening your shared folders", &[]))?),
    };
    let _held = turn::mine()?;
    shares().add(person, &share, password.as_deref())?;
    let words = "%s is shared on networks you trust; others log in as %s, with the password for it";
    say(Kind::Ok, &t(words, &[&share.name, &person.login]));
    Ok(())
}

pub fn share_folders(caller: &str, act: &str, words: &[String]) -> Done {
    let book = here().book()?;
    let person = book.person(caller)?;
    match (act, words) {
        (folders::ADD, words) => share(person, words),
        (folders::REMOVE, [name]) => {
            let _held = turn::mine()?;
            Ok(shares().remove(caller, name)?)
        }
        (folders::PASSWORD, []) => {
            drop(turn::mine()?);
            let password = password_for(&t("opening your shared folders", &[]))?;
            let _held = turn::mine()?;
            shares().password(caller, &password)?;
            say(Kind::Ok, &t("It's what others type from now on", &[]));
            Ok(())
        }
        _ => Err(t("%s isn't something to do with shared folders", &[&act]).into()),
    }
}
