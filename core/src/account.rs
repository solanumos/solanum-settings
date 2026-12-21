use std::path::Path;

use solanum_common::fs;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::outside;

pub const VERB: &str = "name";
pub const NAMES: &str = r#"[^\s:,=\\"\p{Cc}-](?:[^:,=\\"\p{Cc}]{0,62}[^\s:,=\\"\p{Cc}])?"#;
const PEOPLE: &str = "/etc/passwd";
const PROGRAM: &str = "chfn";
const LONGEST: usize = 64;
const MOST: u64 = 1 << 20;
const PATIENCE: u64 = 30;

pub fn full() -> Result<String, String> {
    let uid = unsafe { libc::getuid() }.to_string();
    let text = fs::read_text(Path::new(PEOPLE), MOST)
        .map_err(|error| t("%s couldn't be read: %s", &[&PEOPLE, &error]))?;
    let yours = text.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        (fields.len() == 7 && fields[2] == uid).then(|| fields[4].to_string())
    });
    let words = yours.ok_or_else(|| t("Your account isn't in %s", &[&PEOPLE]))?;
    Ok(name_in(&words))
}

pub fn name_in(words: &str) -> String {
    let name = words.split(',').next().unwrap_or_default();
    name.trim().to_string()
}

pub fn name_ok(name: &str) -> Result<(), String> {
    let refused = |words: &str| Err(t(words, &[]));
    if name.trim().is_empty() {
        return refused("Type a name first");
    }
    if name.chars().count() > LONGEST {
        return refused("A name takes up to 64 letters");
    }
    if name.contains([':', ',', '=', '\\', '"']) || name.chars().any(char::is_control) {
        return refused("A name can't have : , = \\ or \" in it");
    }
    if name != name.trim() || name.starts_with('-') {
        return refused("A name doesn't start with a space or -, or end with a space");
    }
    Ok(())
}

pub fn rename(login: &str, name: &str) -> Result<(), String> {
    name_ok(name)?;
    let args = ["-f", name, "--", login];
    let output = Limit::secs(PATIENCE)
        .capture(PROGRAM, &args)
        .map_err(|error| t("%s didn't run: %s", &[&PROGRAM, &error]))?;
    if output.ok() {
        Ok(())
    } else {
        Err(outside::why(PROGRAM, &output))
    }
}
