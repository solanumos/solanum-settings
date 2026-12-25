use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use solanum_common::config::Conf;
use solanum_common::words::t;

use crate::desktop;
use crate::job::{self, Talk};
use crate::row::{Keep, Kind, Row, VALUE};
use crate::values::{NO, YES};
use crate::{json, lines, links, live, outside, own, programs, radios, root};

fn yes_no(on: bool) -> String {
    if on { YES } else { NO }.to_string()
}

fn or_default(row: &Row, found: Option<String>) -> Result<String, String> {
    found
        .or_else(|| row.default.clone())
        .ok_or_else(|| t("%s has no value yet", &[&row.name]))
}

fn put<'a>(row: &'a Row, value: &'a str) -> &'a str {
    let chosen = row.choices.iter().find(|choice| choice.value == value);
    chosen
        .and_then(|choice| choice.put.as_deref())
        .unwrap_or(value)
}

fn words(row: &Row) -> Option<Vec<&str>> {
    let number = |word: &str| word.starts_with(|first: char| first.is_ascii_digit());
    let choices: Vec<&str> = row.choices.iter().map(|each| each.value.as_str()).collect();
    match row.kind {
        Kind::Toggle => Some(vec![YES, NO]),
        Kind::Choice if !choices.iter().any(|word| number(word)) => Some(choices),
        _ => None,
    }
}

fn known(row: &Row, text: String) -> String {
    let same = |put: &Option<String>| put.as_deref() == Some(&text);
    let chosen = row.choices.iter().find(|choice| same(&choice.put));
    chosen.map_or(text.clone(), |choice| choice.value.clone())
}

fn switched(row: &Row, text: &str, pairs: [(&str, &str); 2]) -> String {
    let pair = pairs.into_iter().find(|(from, _)| *from == text);
    match pair {
        Some((_, to)) if row.kind == Kind::Toggle => to.to_string(),
        _ => text.to_string(),
    }
}

fn printed(row: &Row, get: &[String], field: &str) -> Result<String, String> {
    if field.is_empty() {
        return outside::get(get);
    }
    let printed = json::read(get)?;
    let found = json::at(&printed, field).map(json::text);
    let value = found.ok_or_else(|| t("%s printed no %s", &[&get[0], &field]))?;
    let why = json::at(&printed, &row.why).filter(|_| !row.why.is_empty());
    match why.map(json::text).filter(|why| !why.is_empty()) {
        Some(why) if value == NO => Err(why),
        _ => Ok(value),
    }
}

fn command(row: &Row, value: &str) -> Vec<String> {
    let chosen = row.choices.iter().find(|choice| choice.value == value);
    if let Some(choice) = chosen.filter(|choice| !choice.run.is_empty()) {
        return choice.run.clone();
    }
    let mut command = row.set.clone();
    match command.iter_mut().find(|arg| *arg == VALUE) {
        Some(arg) => *arg = value.to_string(),
        None => command.push(value.to_string()),
    }
    command
}

pub fn value(row: &Row) -> Result<String, String> {
    match row.keep() {
        Keep::Links => links::value(row),
        Keep::Conf { package, file, key } => {
            let conf = Conf::load(package, file);
            let found = match words(row) {
                Some(words) => conf.word(key, &words),
                None => conf.text(key).map(str::to_string),
            };
            or_default(row, found)
        }
        Keep::Line { file, line } => {
            let found = lines::value(file, line).map(|text| known(row, text));
            or_default(row, found)
        }
        Keep::Gsettings { schema, key } => outside::gsettings(schema, key)
            .map(|text| switched(row, &text, [("true", YES), ("false", NO)])),
        Keep::Command { get, field } => printed(row, get, field),
        Keep::Own(own) => (own.get)(),
        Keep::Program { name, .. } => Ok(yes_no(programs::running(name))),
        Keep::Dunst(rule) => outside::dunst_rule(rule).map(yes_no),
        Keep::Rfkill => radios::blocked().map(yes_no),
        Keep::Root(verb) => root::value(verb),
        _ => Err(t("%s has no value", &[&row.name])),
    }
}

pub fn set(row: &Row, value: &str) -> Result<(), String> {
    row.allows(value)?;
    let number = value
        .parse::<f64>()
        .ok()
        .filter(|_| row.kind == Kind::Slider);
    let plain = number.map(|number| (number + 0.0).to_string());
    let value = plain.as_deref().unwrap_or(value);
    match row.keep() {
        Keep::Links => links::set(row, value)?,
        Keep::Conf { package, file, key } => Conf::load(package, file)
            .set(key, value)
            .map_err(|error| t("%s couldn't be changed: %s", &[&row.label, &error]))?,
        Keep::Line { file, line } => lines::set(file, line, put(row, value))?,
        Keep::Gsettings { schema, key } => {
            let text = switched(row, value, [(YES, "true"), (NO, "false")]);
            outside::set_gsettings(schema, key, &text)?;
        }
        Keep::Command { .. } => job::plain(&command(row, value), None)?,
        Keep::Own(own) => (own.set)(value)?,
        Keep::Program { name, start } => programs::set(name, start, value == YES)?,
        Keep::Dunst(rule) => outside::set_dunst_rule(rule, value == YES)?,
        Keep::Rfkill => radios::block(value == YES)?,
        Keep::Root(verb) => root::set(verb, value)?,
        _ => return Err(t("%s can't be changed", &[&row.name])),
    }
    live::after(row, value, put(row, value))
}

fn button(row: &Row) -> Result<&[String], String> {
    match row.keep() {
        Keep::Run(command) => Ok(command),
        _ => Err(t("%s isn't a button", &[&row.name])),
    }
}

pub fn press(row: &Row) -> Result<(), String> {
    if let Keep::Own(own) = row.keep() {
        if row.kind == Kind::Button {
            return (own.set)("");
        }
    }
    let command = button(row)?;
    desktop::start(&command[0], &command[1..])
}

pub fn change(row: &Row, value: Option<&str>, talk: &Talk) -> Result<(), String> {
    match (row.events, value) {
        (false, Some(value)) => match own::steps(&row.name).filter(|_| row.own) {
            Some(steps) => {
                row.allows(value)?;
                steps(value, talk)
            }
            None => set(row, value),
        },
        (false, None) => press(row),
        (true, None) => job::steps(button(row)?, talk),
        (true, Some(value)) => {
            row.allows(value)?;
            job::steps(&command(row, value), talk)?;
            live::after(row, value, value)
        }
    }
}

pub fn values(rows: &[&Row], within: Option<Duration>) -> Vec<Option<String>> {
    let (send, receive) = mpsc::channel();
    for (at, row) in rows.iter().enumerate() {
        if (within.is_some() && row.slow) || !row.valued() {
            continue;
        }
        let row = (*row).clone();
        let send = send.clone();
        thread::spawn(move || send.send((at, value(&row).ok())));
    }
    drop(send);
    let mut found = vec![None; rows.len()];
    let Ok((at, value)) = receive.recv() else {
        return found;
    };
    found[at] = value;
    let until = within.map(|within| Instant::now() + within);
    loop {
        let next = match until {
            Some(until) => receive.recv_timeout(until.saturating_duration_since(Instant::now())),
            None => receive.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match next {
            Ok((at, value)) => found[at] = value,
            Err(_) => return found,
        }
    }
}
