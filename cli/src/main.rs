use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

use settings_core::row::{Kind, Row};
use settings_core::{NO, Settings, YES, desktop};
use solanum_common::words::t;
use solanum_common::{log, print, words};

mod code;
mod lists;
mod pick;
mod show;
mod stop;
mod talk;
mod tui;

const PROGRAM: &str = "solanum-settings";
const HELP: &str = "\
solanum-settings: everything you can change, and what the computer is

Usage: solanum-settings [COMMAND]

  (no command)            open Settings, in a window or in this terminal
  open PAGE [ROW]         open it at a page, or at one of its rows
  --tui                   open it in this terminal
  --tui open PAGE [ROW]   the same, at a page or a row

Rows
  rows [PAGE]             every row, with its name and what it's set to
  get NAME                what one is set to
  set NAME VALUE          change it
  toggle NAME             turn it on or off, or to its next choice
  press NAME              press its button
  pick [NAME]             choose a row in a quick list, then its value

Lists
  lists [PAGE]            every list, with its things and what each can do
  inside LIST ITEM        the settings of one thing
  act LIST ITEM ACTION [TEXT]
                          do something with it

For other programs
  --json                  rows, lists and inside as JSON
  daylight, night, power, quiet, sound, region
                          what the session's own services call";
const WINDOW: &str = "/usr/bin/solanum-settings-gtk";
pub const FAILED: u8 = 1;
pub const REFUSED: u8 = 2;

pub fn said(code: u8, text: &str) -> ExitCode {
    eprintln!("solanum-settings: {text}");
    ExitCode::from(code)
}

fn misused(words: &[&str]) -> ExitCode {
    print::misused(PROGRAM, &t(HELP, &[]), words);
    ExitCode::from(REFUSED)
}

fn find<'a>(rows: &'a [Row], name: &str) -> Result<&'a Row, ExitCode> {
    rows.iter()
        .find(|row| row.name == name)
        .ok_or_else(|| said(REFUSED, &t("There's no row %s here", &[&name])))
}

fn get(row: &Row) -> ExitCode {
    match settings_core::value(row) {
        Ok(value) => {
            println!("{value}");
            ExitCode::SUCCESS
        }
        Err(why) => said(FAILED, &why),
    }
}

fn set(row: &Row, value: &str) -> ExitCode {
    if let Err(why) = row.allows(value) {
        return said(REFUSED, &why);
    }
    changed(row, Some(value))
}

fn ended(done: Result<(), String>) -> ExitCode {
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => said(FAILED, &why),
    }
}

fn changed(row: &Row, value: Option<&str>) -> ExitCode {
    ended(talk::with(|talk| settings_core::change(row, value, talk)))
}

pub fn next(row: &Row, value: &str) -> Option<String> {
    if row.kind == Kind::Toggle {
        return Some(if value == YES { NO } else { YES }.to_string());
    }
    let choices = match row.kind {
        Kind::Choice => row.options(),
        _ => return None,
    };
    let at = choices.iter().position(|choice| choice.value == value);
    let at = at.map_or(0, |at| (at + 1) % choices.len());
    choices.get(at).map(|choice| choice.value.clone())
}

fn toggle(row: &Row) -> ExitCode {
    let value = match settings_core::value(row) {
        Ok(value) => value,
        Err(why) => return said(FAILED, &why),
    };
    match next(row, &value) {
        Some(value) => set(row, &value),
        None => said(REFUSED, &t("%s isn't a toggle or a choice", &[&row.name])),
    }
}

fn shown(all: &Settings, page: &str) -> Result<(), ExitCode> {
    show::known(Some(page))?;
    if !all.shows(page) {
        let words = "The page %s has nothing to show on this computer";
        return Err(said(REFUSED, &t(words, &[&page])));
    }
    Ok(())
}

fn terminal(all: &Settings, page: Option<&str>, row: Option<&str>) -> Result<ExitCode, ExitCode> {
    if !tui::usable() {
        let words = "The pages need a terminal to show in";
        return Err(said(FAILED, &t(words, &[])));
    }
    Ok(tui::open(all.clone(), page, row))
}

fn windowed() -> bool {
    Path::new(WINDOW).exists()
}

fn in_terminal() -> bool {
    tui::usable() && !(windowed() && desktop::here())
}

pub fn open(all: &Settings, page: &str, row: Option<&str>) -> Result<ExitCode, ExitCode> {
    shown(all, page)?;
    if in_terminal() {
        return Ok(tui::open(all.clone(), Some(page), row));
    }
    if windowed() {
        let error = Command::new(WINDOW).arg("open").arg(page).args(row).exec();
        return Err(said(FAILED, &t("%s didn't start: %s", &[&WINDOW, &error])));
    }
    show::plain(all, Some(page))
}

fn window() -> Option<ExitCode> {
    std::env::var_os("WAYLAND_DISPLAY")?;
    let error = windowed().then(|| Command::new(WINDOW).exec())?;
    Some(said(FAILED, &t("%s didn't start: %s", &[&WINDOW, &error])))
}

fn start(all: &Settings) -> Result<ExitCode, ExitCode> {
    if tui::usable() {
        return Ok(tui::open(all.clone(), None, None));
    }
    if std::env::var_os("SWAYSOCK").is_some() {
        return Ok(pick::all(all));
    }
    Err(misused(&[]))
}

fn service(args: &[&str]) -> Option<ExitCode> {
    let done = match args {
        ["daylight"] => {
            settings_core::daylight::follow();
            Ok(())
        }
        ["night"] => settings_core::night::start(),
        ["power"] => settings_core::power::follow(),
        ["quiet"] => {
            settings_core::quiet::follow();
            Ok(())
        }
        ["sound"] => settings_core::quiet::sound(),
        ["region"] => {
            for (key, value) in settings_core::region::now() {
                println!("{key}={value}");
            }
            Ok(())
        }
        _ => return None,
    };
    Some(ended(done))
}

fn wanted(args: &[&str], all: Settings) -> Settings {
    let there = |page: &str, word: &str| {
        let part = all.named(page, word);
        part.is_some_and(|part| part.page() == page)
    };
    match args {
        ["open", ..] if in_terminal() => all,
        ["open", page] => all.only(page),
        ["open", page, word] if there(page, word) => all.only(page),
        _ => all,
    }
}

fn main() -> ExitCode {
    log::start(PROGRAM);
    words::start("settings");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if let ["--help" | "-h"] = args.as_slice() {
        print::help(&t(HELP, &[]));
        return ExitCode::SUCCESS;
    }
    let started = match args.is_empty() {
        true => window(),
        false => service(&args),
    };
    if let Some(code) = started {
        return code;
    }
    let all = wanted(&args, settings_core::load()).here();
    let rows = &all.rows;
    let found = |name| find(rows, name);
    let done = match args.as_slice() {
        ["rows", "--json", page @ ..] if page.len() <= 1 => show::json(&all, page.first().copied()),
        ["rows", page @ ..] if page.len() <= 1 => show::plain(&all, page.first().copied()),
        ["get", name] => found(name).map(get),
        ["set", name, value] => found(name).map(|row| set(row, value)),
        ["toggle", name] => found(name).map(toggle),
        ["press", name] => found(name).map(|row| changed(row, None)),
        ["lists", "--json", page @ ..] if page.len() <= 1 => {
            lists::json(&all, page.first().copied())
        }
        ["lists", page @ ..] if page.len() <= 1 => lists::plain(&all, page.first().copied()),
        ["inside", list, item] => lists::inside(&all, list, item, false),
        ["inside", list, item, "--json"] => lists::inside(&all, list, item, true),
        ["act", list, item, action, text @ ..] if text.len() <= 1 => {
            lists::act(&all, list, item, action, text.first().copied())
        }
        ["pick"] => Ok(pick::all(&all)),
        ["pick", name] => found(name).map(|row| pick::one(&all, row)),
        ["open", page] => open(&all, page, None),
        ["open", page, word] => match all.named(page, word) {
            Some(part) => open(&all, page, Some(part.name())),
            None => found(word).map(|_| ExitCode::SUCCESS),
        },
        [] => start(&all),
        ["--tui"] => terminal(&all, None, None),
        ["--tui", "open", page] => {
            shown(&all, page).and_then(|()| terminal(&all, Some(page), None))
        }
        ["--tui", "open", page, word] => match all.named(page, word) {
            Some(part) => {
                shown(&all, page).and_then(|()| terminal(&all, Some(page), Some(part.name())))
            }
            None => found(word).map(|_| ExitCode::SUCCESS),
        },
        words => Err(misused(words)),
    };
    done.unwrap_or_else(|code| code)
}
