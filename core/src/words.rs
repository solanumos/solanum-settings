use std::path::Path;

use solanum_common::paths;

pub fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

pub fn home(path: &Path) -> String {
    match path.strip_prefix(paths::home()) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

pub fn unfolded(text: &str) -> String {
    match text.strip_prefix("~/") {
        Some(rest) => paths::home().join(rest).display().to_string(),
        None => text.to_string(),
    }
}
