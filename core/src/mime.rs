use std::collections::HashMap;
use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::words::t;

use crate::data;
use crate::entries::{self, Entry};

const FILE: &str = "mimeapps.list";
const CHOSEN: &str = "[Default Applications]";
const ADDED: &str = "[Added Associations]";
const END: &str = ".desktop";
const ALIASES: &str = "/usr/share/mime/aliases";
const MOST: u64 = 1 << 20;

type List = HashMap<String, Vec<String>>;

#[derive(Default)]
struct Aliases(HashMap<String, String>);

pub struct Table {
    pub apps: Vec<Entry>,
    aliases: Aliases,
    chosen: Vec<List>,
    added: Vec<List>,
}

fn configs() -> Vec<PathBuf> {
    let rest = std::env::var_os("XDG_CONFIG_DIRS").filter(|dirs| !dirs.is_empty());
    let rest = rest.unwrap_or_else(|| "/etc/xdg".into());
    let rest = std::env::split_paths(&rest).filter(|path| path.is_absolute());
    std::iter::once(data::config()).chain(rest).collect()
}

fn lists() -> Vec<PathBuf> {
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktops = desktops.to_lowercase();
    let desktops: Vec<&str> = desktops
        .split(':')
        .filter(|name| !name.is_empty())
        .collect();
    let mut folders = configs();
    folders.push(entries::yours());
    folders.extend(entries::others());
    let named = |folder: &PathBuf| {
        let own = desktops.iter().map(|name| format!("{name}-{FILE}"));
        let own = own.chain([FILE.to_string()]);
        own.map(|name| folder.join(name)).collect::<Vec<_>>()
    };
    folders.iter().flat_map(named).collect()
}

impl Aliases {
    fn read() -> Aliases {
        let text = fs::read_text(Path::new(ALIASES), MOST).unwrap_or_default();
        let pairs = text.lines().filter_map(|line| line.split_once(' '));
        let pairs = pairs.map(|(old, new)| (old.to_string(), new.trim().to_string()));
        Aliases(pairs.collect())
    }

    fn real<'a>(&'a self, kind: &'a str) -> &'a str {
        self.0.get(kind).map_or(kind, String::as_str)
    }
}

fn list(text: &str, title: &str, aliases: &Aliases) -> List {
    let pairs = data::section(text, title).into_iter();
    let ids = |text: &str| {
        let ids = text.split(';').map(str::trim);
        let ids = ids.filter_map(|id| id.strip_suffix(END));
        ids.map(str::to_string).collect()
    };
    pairs
        .map(|(kind, text)| (aliases.real(kind).to_string(), ids(text)))
        .collect()
}

impl Table {
    pub fn read() -> Table {
        let texts = lists().into_iter();
        let texts: Vec<String> = texts
            .filter_map(|path| fs::read_text(&path, MOST).ok())
            .collect();
        let aliases = Aliases::read();
        let mut apps = entries::installed();
        apps.retain(|entry| entry.runs() && !entry.is("Hidden"));
        Table {
            apps,
            chosen: texts
                .iter()
                .map(|text| list(text, CHOSEN, &aliases))
                .collect(),
            added: texts
                .iter()
                .map(|text| list(text, ADDED, &aliases))
                .collect(),
            aliases,
        }
    }

    fn app(&self, id: &str) -> Option<&Entry> {
        self.apps.iter().find(|app| app.id == id)
    }

    pub fn opens(&self, app: &Entry, kind: &str) -> bool {
        let mut kinds = app.value("MimeType").split(';');
        kinds.any(|each| self.aliases.real(each.trim()) == kind)
    }

    pub fn usual(&self, kind: &str) -> Option<&Entry> {
        let lists = self.chosen.iter().chain(&self.added);
        let mut ids = lists.filter_map(|list| list.get(kind)).flatten();
        let listed = ids.find_map(|id| self.app(id));
        listed.or_else(|| self.apps.iter().find(|app| self.opens(app, kind)))
    }

    pub fn able(&self, kind: &str) -> Vec<Entry> {
        let able = |app: &&Entry| self.opens(app, kind) && !app.is("NoDisplay");
        let mut able: Vec<Entry> = self.apps.iter().filter(able).cloned().collect();
        let usual = self
            .usual(kind)
            .filter(|usual| !able.iter().any(|app| app.id == usual.id));
        able.extend(usual.cloned());
        able
    }
}

fn with(text: &str, app: &str, kinds: &[&str]) -> String {
    let ours = |line: &str| {
        let key = line.split('=').next().unwrap_or_default().trim();
        line.contains('=') && kinds.contains(&key)
    };
    let mut lines: Vec<String> = Vec::new();
    let (mut inside, mut placed) = (false, false);
    for line in text.lines() {
        let title = line.trim();
        if title.starts_with('[') {
            inside = title == CHOSEN;
        } else if inside && ours(line) {
            continue;
        }
        lines.push(line.to_string());
        if title == CHOSEN && !placed {
            lines.extend(kinds.iter().map(|kind| format!("{kind}={app}{END}")));
            placed = true;
        }
    }
    if !placed {
        lines.push(CHOSEN.to_string());
        lines.extend(kinds.iter().map(|kind| format!("{kind}={app}{END}")));
    }
    lines.join("\n") + "\n"
}

pub fn set(app: &str, kinds: &[&str]) -> Result<(), String> {
    let path = data::config().join(FILE);
    let failed =
        |error: std::io::Error| t("%s couldn't be changed: %s", &[&path.display(), &error]);
    let text = match fs::read_text(&path, MOST) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(failed(error)),
    };
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    folder.map_err(failed)?;
    fs::write(Path::new(&path), with(&text, app, kinds).as_bytes()).map_err(failed)
}
