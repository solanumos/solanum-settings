use std::path::{Path, PathBuf};

use solanum_common::paths;

use crate::question::{Asks, Question};

const MOST: usize = 2000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub typed: String,
    pub names: Vec<String>,
}

pub fn whole(typed: &str) -> PathBuf {
    let home = paths::home();
    match typed.strip_prefix('~') {
        Some("") => home,
        Some(rest) if rest.starts_with('/') => home.join(rest.trim_start_matches('/')),
        _ => home.join(typed),
    }
}

fn split(typed: &str) -> (&str, &str) {
    let at = typed.rfind('/').map_or(0, |at| at + 1);
    typed.split_at(at)
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((start, end)) => {
            let long = name.len() >= start.len() + end.len();
            long && name.starts_with(start) && name.ends_with(end)
        }
        None => pattern == name,
    }
}

impl Question {
    fn takes(&self, path: &Path, name: &str) -> bool {
        if path.is_dir() {
            return true;
        }
        let named = self.items.is_empty() || self.items.iter().any(|each| matches(each, name));
        self.asks != Asks::Folder && named && path.is_file()
    }

    pub fn find(&self, typed: &str) -> Found {
        let (folder, start) = split(typed);
        let place = whole(folder);
        let entries = std::fs::read_dir(&place).into_iter().flatten().flatten();
        let fitting = entries.filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let hidden = name.starts_with('.') && !start.starts_with('.');
            (!hidden && name.starts_with(start)).then_some(name)
        });
        let mut names: Vec<String> = fitting
            .take(MOST)
            .filter_map(|name| {
                let path = place.join(&name);
                self.takes(&path, &name).then(|| match path.is_dir() {
                    true => format!("{folder}{name}/"),
                    false => format!("{folder}{name}"),
                })
            })
            .collect();
        names.sort_by_key(|name| name.to_lowercase());
        Found {
            typed: typed.to_string(),
            names,
        }
    }

    pub fn path(&self, typed: &str) -> Option<String> {
        let path = whole(typed.trim());
        let fits = match self.asks {
            Asks::Folder => path.is_dir(),
            _ => path.is_file(),
        };
        fits.then(|| path.to_string_lossy().into_owned())
    }
}

impl Found {
    pub fn common(&self) -> String {
        let mut names = self.names.iter();
        let first = names.next().cloned().unwrap_or_default();
        names.fold(first, |common, name| {
            let same = common.chars().zip(name.chars());
            let same = same.take_while(|(one, other)| one == other);
            same.map(|(letter, _)| letter).collect()
        })
    }
}
