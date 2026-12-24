use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use solanum_common::paths;

use crate::devices;
use crate::list::List;
use crate::own;
use crate::root;
use crate::row::{Keep, Row};

pub const RFKILL: &str = "/dev/rfkill";

pub fn on_path(program: &str) -> bool {
    let runnable = |path: &Path| {
        path.metadata()
            .is_ok_and(|info| info.is_file() && info.permissions().mode() & 0o111 != 0)
    };
    if program.contains('/') {
        return runnable(Path::new(program));
    }
    let folders = std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
    !program.is_empty()
        && std::env::split_paths(&folders).any(|folder| runnable(&folder.join(program)))
}

fn first(command: &[String]) -> bool {
    command.first().is_some_and(|program| on_path(program))
}

fn any(start: &str) -> bool {
    let (folder, start) = start.rsplit_once('/').unwrap_or((".", start));
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| entry.file_name())
        .any(|name| name.to_string_lossy().starts_with(start))
}

fn needed(paths: &[String]) -> bool {
    paths.iter().all(|path| match path.strip_suffix('*') {
        Some(start) => any(start),
        None => Path::new(path).exists(),
    })
}

impl List {
    pub fn here(&self) -> bool {
        let found = || match self.own {
            true => own::list(&self.name).is_some_and(|live| (live.here)()),
            false => first(&self.get),
        };
        needed(&self.needs) && found()
    }

    pub fn trim(&mut self) {
        self.actions.retain(|does| needed(&does.needs));
    }
}

impl Row {
    pub fn here(&self) -> bool {
        let plugged = self.device.is_empty() || devices::has(&self.device).unwrap_or(true);
        if !plugged || !needed(&self.needs) {
            return false;
        }
        match self.keep() {
            Keep::Links => self
                .choices
                .iter()
                .filter_map(|choice| choice.to.as_deref())
                .all(|to| Path::new(to).is_file()),
            Keep::Conf { package, file, .. } => {
                self.default.is_some() || paths::package(package).join(file).is_file()
            }
            Keep::Gsettings { .. } => on_path("gsettings"),
            Keep::Program { start, .. } => first(start),
            Keep::Dunst(_) => on_path("dunstctl"),
            Keep::Rfkill => Path::new(RFKILL).exists(),
            Keep::Command { get, .. } => {
                let runs = || self.choices.iter().all(|choice| first(&choice.run));
                first(get) && (first(&self.set) || (self.set.is_empty() && runs()))
            }
            Keep::Own(own) => (own.here)(),
            Keep::Run(run) => first(run),
            Keep::Root(verb) => root::here(verb),
            Keep::Line { .. } | Keep::Nothing => true,
        }
    }
}
