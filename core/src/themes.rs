use crate::{json, outside};

pub const PROGRAM: &str = "solanum-theme";
const PATIENCE: u64 = 120;

pub fn slug(name: &str) -> String {
    name.trim().to_lowercase().replace(' ', "-")
}

pub fn all() -> Vec<(String, String)> {
    let listed = outside::run(PROGRAM, &["list"]).map(|output| output.text());
    let names = listed.unwrap_or_default();
    let names = names.lines().filter(|name| !name.trim().is_empty());
    names.map(|name| (slug(name), name.to_string())).collect()
}

pub fn pretty(theme: &str) -> String {
    let found = all().into_iter().find(|(name, _)| name == theme);
    found.map_or_else(|| theme.to_string(), |(_, pretty)| pretty)
}

pub fn current() -> Result<String, String> {
    outside::run(PROGRAM, &["current"]).map(|output| slug(&output.text()))
}

pub fn set(theme: &str) -> Result<String, String> {
    let output = outside::run_within(PATIENCE, PROGRAM, &["set", theme])?;
    Ok(outside::last(&output.errors()))
}

pub fn dark(theme: &str) -> Result<bool, String> {
    let command = [PROGRAM, "palette", theme].map(str::to_string);
    let palette = json::read(&command)?;
    Ok(palette["mode"] == "dark")
}
