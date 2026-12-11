use solanum_common::run::{Limit, Output};
use solanum_common::words::t;

const KINDS: [&str; 8] = [
    "byte", "int16", "uint16", "int32", "uint32", "int64", "uint64", "double",
];

fn run(program: &str, args: &[&str]) -> Result<Output, String> {
    let output = Limit::secs(10)
        .capture(program, args)
        .map_err(|error| t("%s didn't run: %s", &[&program, &error]))?;
    if output.ok() {
        Ok(output)
    } else {
        Err(t("%s failed: %s", &[&program, &output.errors().trim()]))
    }
}

pub fn gsettings(schema: &str, key: &str) -> Result<String, String> {
    let text = run("gsettings", &["get", schema, key])?.text();
    let text = text.trim();
    let text = match text.split_once(' ') {
        Some((kind, rest)) if KINDS.contains(&kind) => rest,
        _ => text,
    };
    Ok(text.trim_matches('\'').to_string())
}

pub fn set_gsettings(schema: &str, key: &str, value: &str) -> Result<(), String> {
    run("gsettings", &["set", schema, key, value]).map(drop)
}

pub fn get(command: &[String]) -> Result<String, String> {
    let args: Vec<&str> = command[1..].iter().map(String::as_str).collect();
    let text = run(&command[0], &args)?.text();
    Ok(text.lines().next().unwrap_or_default().trim().to_string())
}

pub fn put(command: &[String], value: &str) -> Result<(), String> {
    let mut args: Vec<&str> = command[1..].iter().map(String::as_str).collect();
    args.push(value);
    run(&command[0], &args).map(drop)
}

pub fn dunst_rule(rule: &str) -> Result<bool, String> {
    let output = run("dunstctl", &["rules", "--json"])?;
    let rules: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| t("dunstctl's rules couldn't be read: %s", &[&error]))?;
    let found = rules["data"][0]
        .as_array()
        .into_iter()
        .flatten()
        .find(|each| each["name"]["data"] == rule);
    found
        .and_then(|each| each["enabled"]["data"].as_bool())
        .ok_or_else(|| t("dunst has no rule %s", &[&rule]))
}

pub fn set_dunst_rule(rule: &str, on: bool) -> Result<(), String> {
    let state = if on { "enable" } else { "disable" };
    run("dunstctl", &["rule", rule, state]).map(drop)
}
