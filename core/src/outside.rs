use std::collections::HashMap;
use std::fmt::Display;

use solanum_common::log;
use solanum_common::run::{Limit, Output};
use solanum_common::words::t;

const KINDS: [&str; 8] = [
    "byte", "int16", "uint16", "int32", "uint32", "int64", "uint64", "double",
];

const PATIENCE: u64 = 10;
const USAGE: &str = "usage:";

fn usage(line: &str) -> bool {
    line.get(..USAGE.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(USAGE))
}

pub fn last(text: &str) -> String {
    let said = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let lines: Vec<&str> = said.collect();
    let help = lines.iter().position(|line| usage(line)).unwrap_or(0);
    let said = if help > 0 { &lines[..help] } else { &lines };
    said.last().copied().unwrap_or_default().to_string()
}

pub fn why(program: &str, output: &Output) -> String {
    let name = program.rsplit('/').next().unwrap_or(program);
    if output.timed_out {
        return t("%s took too long", &[&name]);
    }
    let said = last(&output.errors());
    let own = format!("{name}: ");
    let said = [own.as_str(), "Error: "]
        .iter()
        .fold(said.as_str(), |said, start| {
            said.strip_prefix(start).unwrap_or(said)
        });
    match output.code {
        _ if !said.is_empty() => said.to_string(),
        Some(code) => t("%s ended with code %d", &[&name, &code]),
        None => t("%s was stopped", &[&name]),
    }
}

fn checked(limit: &Limit, program: &str, args: &[&str]) -> Result<Output, String> {
    let output = limit
        .capture(program, args)
        .map_err(|error| t("%s didn't run: %s", &[&program, &error]))?;
    if output.ok() {
        Ok(output)
    } else {
        Err(why(program, &output))
    }
}

pub fn run_within(seconds: u64, program: &str, args: &[&str]) -> Result<Output, String> {
    checked(&Limit::secs(seconds), program, args)
}

pub fn run(program: &str, args: &[&str]) -> Result<Output, String> {
    run_within(PATIENCE, program, args)
}

fn bare(text: &str) -> String {
    let quote = text
        .chars()
        .next()
        .filter(|mark| ['\'', '"'].contains(mark));
    let inside = quote.and_then(|mark| text.strip_prefix(mark)?.strip_suffix(mark));
    let Some(inside) = inside else {
        return text.to_string();
    };
    let mut escaped = false;
    let kept = inside.chars().filter(|letter| {
        escaped = *letter == '\\' && !escaped;
        !escaped
    });
    kept.collect()
}

fn setting(limit: &Limit, schema: &str, key: &str) -> Result<String, String> {
    let text = checked(limit, "gsettings", &["get", schema, key])?.text();
    let text = text.trim();
    let text = match text.split_once(' ') {
        Some((kind, rest)) if KINDS.contains(&kind) => rest,
        _ => text,
    };
    Ok(bare(text))
}

pub fn gsettings(schema: &str, key: &str) -> Result<String, String> {
    setting(&Limit::secs(PATIENCE), schema, key)
}

pub fn usual(schema: &str, key: &str) -> Result<String, String> {
    let fresh = Limit::secs(PATIENCE).env("GSETTINGS_BACKEND", "memory");
    setting(&fresh, schema, key)
}

pub fn set_gsettings(schema: &str, key: &str, value: &str) -> Result<(), String> {
    run("gsettings", &["set", schema, key, value]).map(drop)
}

pub fn set_words(schema: &str, key: &str, words: &str) -> Result<(), String> {
    let escaped = words.replace('\\', "\\\\").replace('\'', "\\'");
    set_gsettings(schema, key, &format!("'{escaped}'"))
}

pub fn reset_gsettings(schema: &str, key: &str) -> Result<(), String> {
    run("gsettings", &["reset", schema, key]).map(drop)
}

pub fn get(command: &[String]) -> Result<String, String> {
    let args: Vec<&str> = command[1..].iter().map(String::as_str).collect();
    let text = run(&command[0], &args)?.text();
    Ok(text.lines().next().unwrap_or_default().trim().to_string())
}

pub fn dunst_rules() -> Result<HashMap<String, bool>, String> {
    let silent = |why: &dyn Display| {
        log::warn(format_args!("dunstctl's rules couldn't be read: {why}"));
        t("Notifications aren't running. Log out and in again", &[])
    };
    let output = run("dunstctl", &["rules", "--json"]).map_err(|why| silent(&why))?;
    let rules: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|error| silent(&error))?;
    let rules = rules["data"][0].as_array().into_iter().flatten();
    let pair = |rule: &serde_json::Value| {
        let name = rule["name"]["data"].as_str()?;
        Some((name.to_string(), rule["enabled"]["data"].as_bool()?))
    };
    Ok(rules.filter_map(pair).collect())
}

pub fn dunst_rule(rule: &str) -> Result<bool, String> {
    let on = dunst_rules()?.get(rule).copied();
    on.ok_or_else(|| {
        t(
            "It isn't set up in this session yet. Log out and in again",
            &[],
        )
    })
}

pub fn set_dunst_rule(rule: &str, on: bool) -> Result<(), String> {
    let state = if on { "enable" } else { "disable" };
    run("dunstctl", &["rule", rule, state]).map(drop)
}
