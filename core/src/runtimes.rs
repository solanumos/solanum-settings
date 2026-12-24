use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use solanum_common::fs;

use crate::walk::{BLOCK, Walk, With, never};

const APP: &str = "app";
const RUNTIME: &str = "runtime";
const ACTIVE: &str = "active";
const EXTENSION: &str = "Extension ";
const MOST: u64 = 1 << 20;
const SHARED: u64 = 2;
const SYSTEM: &str = "system:";
const USER: &str = "user:";

type Groups = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ref {
    pub kind: String,
    pub id: String,
    pub arch: String,
    pub branch: String,
    pub system: bool,
    folder: PathBuf,
    groups: Groups,
}

pub fn groups(text: &str) -> Groups {
    let mut found = Groups::new();
    let mut group = None;
    for line in text.lines().map(str::trim) {
        let title = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'));
        if let Some(title) = title {
            found.entry(title.to_string()).or_default();
            group = Some(title.to_string());
        } else if let (Some(group), Some((key, value))) = (&group, line.split_once('=')) {
            let into = found.entry(group.clone()).or_default();
            into.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    found
}

fn names(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.path().is_dir());
    let mut names: Vec<String> = folders
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

impl Ref {
    fn name(&self) -> String {
        format!("{}/{}/{}/{}", self.kind, self.id, self.arch, self.branch)
    }

    pub fn whole(&self) -> String {
        let place = if self.system { SYSTEM } else { USER };
        format!("{place}{}", self.name())
    }

    fn value(&self, group: &str, key: &str) -> &str {
        let value = self.groups.get(group).and_then(|group| group.get(key));
        value.map_or("", String::as_str)
    }

    fn runs_on(&self, other: &Ref) -> bool {
        let wanted = format!("{}/{}/{}", other.id, other.arch, other.branch);
        let keys = [
            ("Application", "runtime"),
            ("Application", "sdk"),
            ("Runtime", "runtime"),
            ("Runtime", "sdk"),
        ];
        keys.iter()
            .any(|(group, key)| self.value(group, key) == wanted)
    }

    fn branches(&self, point: &BTreeMap<String, String>) -> Vec<String> {
        let value = |key: &str| point.get(key).filter(|value| !value.is_empty());
        let listed = value("versions").or_else(|| value("version"));
        let listed = listed.unwrap_or(&self.branch).split(';').map(str::trim);
        let listed = listed.filter(|each| !each.is_empty());
        listed.map(str::to_string).collect()
    }

    fn takes(&self, other: &Ref) -> bool {
        if other.value("ExtensionOf", "ref") == self.name() {
            return true;
        }
        self.groups.iter().any(|(group, point)| {
            let Some(name) = group.strip_prefix(EXTENSION) else {
                return false;
            };
            let name = name.split('@').next().unwrap_or(name);
            let under = point.get("subdirectories").is_some_and(|on| on == "true");
            let named = other.id == name
                || (under
                    && other
                        .id
                        .strip_prefix(name)
                        .is_some_and(|rest| rest.starts_with('.')));
            named && self.branches(point).contains(&other.branch)
        })
    }
}

pub fn installed(root: &Path, system: bool) -> Vec<Ref> {
    let mut found = Vec::new();
    for kind in [APP, RUNTIME] {
        let kinds = root.join(kind);
        for id in names(&kinds) {
            for arch in names(&kinds.join(&id)) {
                for branch in names(&kinds.join(&id).join(&arch)) {
                    let folder = kinds.join(&id).join(&arch).join(&branch).join(ACTIVE);
                    if !folder.is_dir() {
                        continue;
                    }
                    let text = fs::read_text(&folder.join("metadata"), MOST).unwrap_or_default();
                    found.push(Ref {
                        kind: kind.to_string(),
                        id: id.clone(),
                        arch: arch.clone(),
                        branch,
                        system,
                        groups: groups(&text),
                        folder,
                    });
                }
            }
        }
    }
    found
}

pub fn pinned(root: &Path) -> Vec<String> {
    let text = fs::read_text(&root.join("repo/config"), MOST).unwrap_or_default();
    let groups = groups(&text);
    let pinned = groups.get("core").and_then(|core| core.get("xa.pinned"));
    let pinned = pinned.map_or("", String::as_str).split(';');
    let pinned = pinned.map(str::trim).filter(|pattern| !pattern.is_empty());
    pinned.map(str::to_string).collect()
}

fn matches(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern.split_first(), name.split_first()) {
        (None, None) => true,
        (Some((b'*', rest)), _) => {
            let end = name.iter().position(|byte| *byte == b'/');
            (0..=end.unwrap_or(name.len())).any(|at| matches(rest, &name[at..]))
        }
        (Some((one, rest)), Some((other, left))) => one == other && matches(rest, left),
        _ => false,
    }
}

pub fn unused(refs: &[Ref], pinned: &[String]) -> Vec<Ref> {
    let kept = |each: &Ref| {
        let name = each.name();
        let fits = |pattern: &String| matches(pattern.as_bytes(), name.as_bytes());
        each.kind == APP || pinned.iter().any(fits)
    };
    let mut used: Vec<bool> = refs.iter().map(kept).collect();
    let mut queue: Vec<usize> = (0..refs.len()).filter(|at| used[*at]).collect();
    while let Some(user) = queue.pop() {
        for (at, each) in refs.iter().enumerate() {
            let needs = refs[user].runs_on(each) || refs[user].takes(each);
            if !used[at] && each.kind == RUNTIME && needs {
                used[at] = true;
                queue.push(at);
            }
        }
    }
    let left = refs.iter().zip(used).filter(|(_, used)| !used);
    left.map(|(each, _)| each.clone()).collect()
}

pub fn placed(names: &[String], system: bool) -> Vec<&str> {
    let place = if system { SYSTEM } else { USER };
    let ours = names.iter().filter_map(|name| name.strip_prefix(place));
    ours.collect()
}

pub fn size(refs: &[Ref]) -> u64 {
    let mut walk = Walk::new(&never, None);
    let mut total = 0;
    for each in refs {
        let Ok(folder) = each.folder.canonicalize() else {
            continue;
        };
        walk.with(
            &folder,
            &mut With {
                skip: &[],
                each: &mut |_, info| {
                    if info.is_file() && info.nlink() <= SHARED {
                        total += info.blocks() * BLOCK;
                    }
                },
            },
        );
    }
    total
}
