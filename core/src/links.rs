use std::io;
use std::path::{Path, PathBuf};

use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::row::{Choice, Row};

fn place(link: &str) -> PathBuf {
    paths::yours(link)
}

fn state(row: &Row, link: &str) -> Result<Option<PathBuf>, String> {
    let path = place(link);
    let ours = |target: &Path| {
        let same = |choice: &&Choice| choice.link.as_deref() == Some(link);
        row.choices
            .iter()
            .filter(same)
            .any(|choice| choice.to.as_deref().map(Path::new) == Some(target))
    };
    match std::fs::read_link(&path) {
        Ok(target) if ours(&target) => Ok(Some(target)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        _ => Err(t(
            "%s is your own file, so Settings leaves it as it is",
            &[&path.display()],
        )),
    }
}

pub fn value(row: &Row) -> Result<String, String> {
    for choice in &row.choices {
        let (Some(link), Some(to)) = (&choice.link, &choice.to) else {
            continue;
        };
        if state(row, link)?.is_some_and(|target| target == Path::new(to)) {
            return Ok(choice.value.clone());
        }
    }
    let plain = row.choices.iter().find(|choice| choice.link.is_none());
    Ok(plain.map(|choice| choice.value.clone()).unwrap_or_default())
}

pub fn set(row: &Row, value: &str) -> Result<(), String> {
    for link in row
        .choices
        .iter()
        .filter_map(|choice| choice.link.as_deref())
    {
        state(row, link)?;
    }
    let failed =
        |path: &Path, error: io::Error| t("%s couldn't be changed: %s", &[&path.display(), &error]);
    let chosen = row.choices.iter().find(|choice| choice.value == value);
    if let Some(Choice {
        link: Some(link),
        to: Some(to),
        ..
    }) = chosen
    {
        let path = place(link);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|error| failed(folder, error))?;
        }
        fs::link(Path::new(to), &path).map_err(|error| failed(&path, error))?;
    }
    for choice in row.choices.iter().filter(|choice| choice.value != value) {
        let (Some(link), Some(to)) = (&choice.link, &choice.to) else {
            continue;
        };
        let path = place(link);
        if std::fs::read_link(&path).is_ok_and(|target| target == Path::new(to)) {
            std::fs::remove_file(&path).map_err(|error| failed(&path, error))?;
        }
    }
    Ok(())
}
