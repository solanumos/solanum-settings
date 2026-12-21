use std::collections::BTreeMap;

use serde_json::Value;
use solanum_common::events::clean;
use solanum_common::log::redact;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;

pub const PROGRAM: &str = "journalctl";
const OURS: &str = "solanum";
const NAME: &str = "SYSLOG_IDENTIFIER";
const FIELDS: &str = "--output-fields=SYSLOG_IDENTIFIER,PRIORITY,MESSAGE";
const WARNING: u8 = 4;
const INFO: u8 = 6;
const MANY: &str = "--lines=5000";
const SIZE: usize = 32 << 20;
const PATIENCE: u64 = 30;
const LONGEST: usize = 300;
const MICROS: i64 = 1_000_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub program: String,
    pub text: String,
    pub at: i64,
    pub warns: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub lines: usize,
    pub warnings: usize,
    pub last: i64,
}

fn journal(args: &[&str]) -> Result<String, String> {
    let quiet = [&["--quiet", "--no-pager"], args].concat();
    let output = Limit::secs(PATIENCE)
        .most(SIZE)
        .capture(PROGRAM, &quiet)
        .map_err(|error| t("%s didn't run: %s", &[&PROGRAM, &error]))?;
    match output.ok() || output.cut_short {
        true => Ok(output.text()),
        false => Err(outside::why(PROGRAM, &output)),
    }
}

fn ours(name: &str) -> bool {
    let rest = name.strip_prefix(OURS);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

pub fn line(text: &str) -> Option<Line> {
    let entry: Value = serde_json::from_str(text).ok()?;
    let number = |key: &str| entry[key].as_str()?.parse::<i64>().ok();
    let program = entry[NAME].as_str().filter(|name| ours(name))?;
    let priority = number("PRIORITY").unwrap_or(i64::from(INFO));
    let message = entry["MESSAGE"].as_str().unwrap_or_default();
    let message: String = clean(message).trim().chars().take(LONGEST).collect();
    Some(Line {
        program: program.to_string(),
        text: redact(&message),
        at: number("__REALTIME_TIMESTAMP")? / MICROS,
        warns: priority <= i64::from(WARNING),
    })
}

fn names() -> Result<Vec<String>, String> {
    let all = journal(&["--field", NAME])?;
    let all = all.lines().filter(|name| ours(name));
    Ok(all.map(str::to_string).collect())
}

fn lines(names: &[String], many: &str) -> Result<Vec<Line>, String> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let wanted: Vec<String> = names
        .iter()
        .map(|name| format!("--identifier={name}"))
        .collect();
    let mut args = vec!["--boot", "--reverse", "--output=json", FIELDS, many];
    args.extend(wanted.iter().map(String::as_str));
    Ok(journal(&args)?.lines().filter_map(line).collect())
}

pub fn counted(lines: &[Line]) -> Vec<Program> {
    let mut found: BTreeMap<&str, Program> = BTreeMap::new();
    for line in lines {
        let program = found.entry(&line.program).or_default();
        program.name.clone_from(&line.program);
        program.lines += 1;
        program.warnings += usize::from(line.warns);
        program.last = program.last.max(line.at);
    }
    let mut found: Vec<Program> = found.into_values().collect();
    found.sort_by_key(|program| std::cmp::Reverse((program.warnings > 0, program.last)));
    found
}

pub fn programs() -> Result<Vec<Program>, String> {
    Ok(counted(&lines(&names()?, MANY)?))
}

pub fn of(program: &str, many: usize) -> Result<Vec<Line>, String> {
    if !ours(program) {
        return Err(t("%s isn't one of Solanum's programs", &[&program]));
    }
    lines(&[program.to_string()], &format!("--lines={many}"))
}
