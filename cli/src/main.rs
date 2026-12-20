use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

use settings_core::row::{Kind, Row};
use settings_core::{NO, YES, pages};
use solanum_common::words::t;
use solanum_common::{log, words};

mod pick;
mod show;

const USAGE: &str = "usage: solanum-settings [rows [--json] [PAGE] | get NAME | set NAME VALUE | toggle NAME | pick [NAME] | open PAGE [ROW]]";
const WINDOW: &str = "/usr/bin/solanum-settings-gtk";
pub const FAILED: u8 = 1;
const REFUSED: u8 = 2;

pub fn said(code: u8, text: &str) -> ExitCode {
    eprintln!("solanum-settings: {text}");
    ExitCode::from(code)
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
    match settings_core::set(row, value) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => said(FAILED, &why),
    }
}

pub fn next(row: &Row, value: &str) -> Option<String> {
    let at = row.choices.iter().position(|choice| choice.value == value);
    match row.kind {
        Kind::Toggle => Some(if value == YES { NO } else { YES }.to_string()),
        Kind::Choice => {
            let at = at.map_or(0, |at| (at + 1) % row.choices.len());
            Some(row.choices[at].value.clone())
        }
        _ => None,
    }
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

pub fn open(rows: &[Row], page: &str, row: Option<&str>) -> Result<ExitCode, ExitCode> {
    if pages::find(page).is_none() {
        return Err(said(REFUSED, &t("There's no page %s", &[&page])));
    }
    if !rows.iter().any(|row| row.page == page) {
        let words = "The page %s has nothing to show on this computer";
        return Err(said(REFUSED, &t(words, &[&page])));
    }
    if Path::new(WINDOW).exists() {
        let error = Command::new(WINDOW).arg("open").arg(page).args(row).exec();
        return Err(said(FAILED, &t("%s didn't start: %s", &[&WINDOW, &error])));
    }
    show::plain(rows, Some(page))
}

fn start(rows: &[Row]) -> Result<ExitCode, ExitCode> {
    let display = std::env::var_os("WAYLAND_DISPLAY").is_some();
    if display && Path::new(WINDOW).exists() {
        let error = Command::new(WINDOW).exec();
        return Err(said(FAILED, &t("%s didn't start: %s", &[&WINDOW, &error])));
    }
    if std::env::var_os("SWAYSOCK").is_some() {
        return Ok(pick::all(rows));
    }
    Err(said(REFUSED, USAGE))
}

fn main() -> ExitCode {
    log::start("solanum-settings");
    words::start("settings");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let rows: Vec<Row> = settings_core::load()
        .into_iter()
        .filter(Row::here)
        .collect();
    let found = |name| find(&rows, name);
    let done = match args.as_slice() {
        ["rows", "--json", page @ ..] if page.len() <= 1 => {
            show::json(&rows, page.first().copied())
        }
        ["rows", page @ ..] if page.len() <= 1 => show::plain(&rows, page.first().copied()),
        ["get", name] => found(name).map(get),
        ["set", name, value] => found(name).map(|row| set(row, value)),
        ["toggle", name] => found(name).map(toggle),
        ["pick"] => Ok(pick::all(&rows)),
        ["pick", name] => found(name).map(|row| pick::one(&rows, row)),
        ["open", page] => open(&rows, page, None),
        ["open", page, row] => match pages::row(&rows, page, row) {
            Some(row) => open(&rows, page, Some(&row.name)),
            None => found(row).map(|_| ExitCode::SUCCESS),
        },
        [] => start(&rows),
        _ => Err(said(REFUSED, USAGE)),
    };
    done.unwrap_or_else(|code| code)
}
