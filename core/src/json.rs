use std::collections::HashSet;

use serde_json::Value;
use solanum_common::events::clean;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::check::condition;
use crate::list::{Fields, Item, List, status};
use crate::outside::why;
use crate::values::{NO, YES};

const MOST: usize = 500;
const LONGEST: usize = 1024;
const SIZE: usize = 8 << 20;

pub fn at<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.')
        .filter(|part| !part.is_empty())
        .try_fold(value, |value, part| value.get(part))
}

pub fn text(value: &Value) -> String {
    match value {
        Value::Null | Value::Object(_) => String::new(),
        Value::Bool(yes) => if *yes { YES } else { NO }.to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => clean(text).trim().to_string(),
        Value::Array(all) => {
            let all: Vec<String> = all.iter().map(text).collect();
            let all: Vec<&str> = all.iter().map(String::as_str).collect();
            joined(&all)
        }
    }
}

fn joined(words: &[&str]) -> String {
    let words: Vec<&str> = words
        .iter()
        .copied()
        .filter(|word| !word.is_empty())
        .collect();
    words.join(", ")
}

fn field(item: &Value, name: &str) -> String {
    at(item, name)
        .filter(|_| !name.is_empty())
        .map(text)
        .unwrap_or_default()
}

fn fields(item: &Value, names: &Fields) -> String {
    let words: Vec<String> = names
        .names()
        .into_iter()
        .map(|name| field(item, name))
        .collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    joined(&words)
}

fn lines(value: &Value) -> String {
    let lines: Vec<String> = match value {
        Value::String(words) => words.lines().map(|line| clean(line).into_owned()).collect(),
        Value::Array(all) => all.iter().map(text).collect(),
        _ => vec![text(value)],
    };
    lines.join("\n").trim().to_string()
}

fn said(item: &Value, names: &Fields) -> Vec<String> {
    let names = names.names().into_iter();
    let words = names.map(|name| at(item, name).map(lines));
    words.map(Option::unwrap_or_default).collect()
}

fn offered(item: &Value, only: &str) -> bool {
    match condition(only) {
        Some((name, same, wanted)) => (field(item, name) == wanted) == same,
        None => only.is_empty() || !matches!(field(item, only).as_str(), "" | NO),
    }
}

pub fn texts(value: &Value) -> Vec<String> {
    let all = value.as_array().into_iter().flatten();
    all.map(text).collect()
}

pub fn command(program: &str, args: &[&str]) -> Vec<String> {
    let words = std::iter::once(program).chain(args.iter().copied());
    words.map(str::to_string).collect()
}

pub fn from(program: &str, args: &[&str]) -> Result<Value, String> {
    read(&command(program, args))
}

pub fn read(command: &[String]) -> Result<Value, String> {
    let program = &command[0];
    let output = Limit::secs(60)
        .most(SIZE)
        .capture(program, &command[1..])
        .map_err(|error| t("%s didn't run: %s", &[program, &error]))?;
    if !output.ok() {
        return Err(why(program, &output));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| t("%s didn't print JSON: %s", &[program, &error]))
}

pub fn items(list: &List) -> Result<Vec<Item>, String> {
    let printed = read(&list.get)?;
    let reason = field(&printed, &list.why);
    if !reason.is_empty() {
        return Err(reason);
    }
    let found = at(&printed, &list.at).and_then(Value::as_array);
    let found = found.ok_or_else(|| t("%s printed no list", &[&list.get[0]]))?;
    let helps = list.item.detail.names() == ["detail"];
    let mut seen = HashSet::new();
    let items = found.iter().take(MOST).filter_map(|each| {
        let id = field(each, &list.item.id);
        if id.is_empty() || id.len() > LONGEST || !seen.insert(id.clone()) {
            return None;
        }
        let word = field(each, &list.item.mark);
        let label = fields(each, &list.item.label);
        let said = said(each, &list.item.detail);
        let detail = match helps {
            true => said.concat(),
            false => fields(each, &list.item.detail),
        };
        let actions = list.actions.iter();
        let actions = actions.filter(|does| !does.whole && offered(each, &does.only));
        Some(Item {
            actions: actions.map(|does| does.action(&label, &detail)).collect(),
            detail,
            said,
            value: fields(each, &list.item.value),
            mark: status(list.marks.get(&word).unwrap_or(&word)),
            id,
            label,
            helps,
            ..Item::default()
        })
    });
    Ok(items.collect())
}
