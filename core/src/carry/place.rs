use std::collections::BTreeSet;
use std::fs::{DirBuilder, File};
use std::io::{self, Read};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use solanum_common::words::t;

use super::find::{Found, Kept, within};
use super::pack::Carried;

const RUNS: u32 = 0o100;
const CHUNK: usize = 1 << 16;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub changed: Vec<String>,
    pub new: Vec<String>,
    pub aside: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub path: String,
    pub whole: bool,
    pub old: bool,
    pub new: bool,
}

pub struct Places {
    pub root: PathBuf,
    pub staged: PathBuf,
    pub aside: PathBuf,
}

fn alike(one: &Path, two: &Path) -> io::Result<bool> {
    let (mut one, mut two) = (File::open(one)?, File::open(two)?);
    if one.metadata()?.len() != two.metadata()?.len() {
        return Ok(false);
    }
    let mut chunks = (vec![0; CHUNK], vec![0; CHUNK]);
    loop {
        let read = one.read(&mut chunks.0)?;
        two.read_exact(&mut chunks.1[..read])?;
        if read == 0 || chunks.0[..read] != chunks.1[..read] {
            return Ok(read == 0);
        }
    }
}

fn same(one: (&Path, &Kept), two: (&Path, &Kept)) -> bool {
    match (one.1, two.1) {
        (Kept::Link(one), Kept::Link(two)) => one == two,
        (Kept::File(mode), Kept::File(other)) => {
            mode & RUNS == other & RUNS && alike(one.0, two.0).unwrap_or(false)
        }
        _ => false,
    }
}

pub struct Side<'a>(pub &'a Path, pub &'a Found);

impl Side<'_> {
    pub fn holds(&self, rel: &str, next: &Kept, staged: &Path) -> bool {
        let before = self.1.kept.get(rel);
        before.is_some_and(|before| same((&self.0.join(rel), before), (&staged.join(rel), next)))
    }
}

pub fn plan(root: &Path, here: &Found, staged: &Path, carried: &Carried) -> Plan {
    let mut plan = Plan::default();
    for (rel, kept) in &carried.kept {
        match here.kept.contains_key(rel) {
            _ if Side(root, here).holds(rel, kept, staged) => {}
            true => plan.changed.push(rel.clone()),
            false if here.left.iter().any(|left| within(rel, left)) => {}
            false => plan.new.push(rel.clone()),
        }
    }
    let gone = here
        .kept
        .keys()
        .filter(|rel| !carried.kept.contains_key(*rel));
    plan.aside = gone.cloned().collect();
    plan
}

fn top(rel: &str) -> &str {
    rel.split('/').next().unwrap_or(rel)
}

impl Plan {
    pub fn empty(&self) -> bool {
        self.changed.is_empty() && self.new.is_empty() && self.aside.is_empty()
    }

    fn all(&self) -> impl Iterator<Item = &String> {
        self.changed.iter().chain(&self.new).chain(&self.aside)
    }

    pub fn tops(&self) -> BTreeSet<&str> {
        self.all().map(|rel| top(rel)).collect()
    }

    pub fn steps(&self, here: &Found, carried: &Carried) -> Vec<Step> {
        let mut steps = Vec::new();
        for name in self.tops() {
            let under = |rel: &&String| within(rel, name);
            if !here.left.iter().any(|left| within(left, name)) {
                steps.push(Step {
                    path: name.to_string(),
                    whole: true,
                    old: here.kept.keys().any(|rel| within(rel, name)),
                    new: carried.kept.keys().any(|rel| within(rel, name)),
                });
                continue;
            }
            let each = self.all().filter(under).map(|rel| Step {
                path: rel.clone(),
                whole: false,
                old: here.kept.contains_key(rel),
                new: carried.kept.contains_key(rel),
            });
            steps.extend(each);
        }
        steps
    }
}

fn made(folder: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

fn moved(from: &Path, to: &Path) -> io::Result<()> {
    if to.symlink_metadata().is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    std::fs::rename(from, to)
}

fn beside(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

impl Places {
    fn stays(&self, rel: &str, error: &io::Error) -> String {
        t("%s stays as it was: %s", &[&rel, error])
    }

    fn put_aside(&self, step: &Step) -> io::Result<()> {
        let (now, aside) = (self.root.join(&step.path), self.aside.join(&step.path));
        made(beside(&aside))?;
        match now.symlink_metadata() {
            Ok(_) => moved(&now, &aside),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match step.whole && self.staged.join(&step.path).is_dir() {
                    true => made(&aside),
                    false => Ok(()),
                }
            }
            Err(error) => Err(error),
        }
    }

    fn put_in(&self, step: &Step) -> io::Result<()> {
        if !step.new {
            return Ok(());
        }
        let now = self.root.join(&step.path);
        std::fs::create_dir_all(beside(&now))?;
        moved(&self.staged.join(&step.path), &now)
    }

    fn give_back(&self, step: &Step, problems: &mut Vec<String>) {
        let (now, aside) = (self.root.join(&step.path), self.aside.join(&step.path));
        let staged = self.staged.join(&step.path);
        let there = |path: &Path| path.symlink_metadata().is_ok();
        let undone = match step.new && !there(&staged) && there(&now) {
            true => moved(&now, &staged),
            false => Ok(()),
        };
        let undone = undone.and_then(|()| match step.old && there(&aside) {
            true => moved(&aside, &now),
            false => Ok(()),
        });
        if let Err(error) = undone {
            problems.push(self.stays(&step.path, &error));
        }
    }

    pub fn apply(&self, steps: &[Step]) -> Result<(), String> {
        for (at, step) in steps.iter().enumerate() {
            let done = self.put_aside(step).and_then(|()| self.put_in(step));
            let Err(error) = done else {
                continue;
            };
            let mut problems = vec![self.stays(&step.path, &error)];
            for step in steps[..=at].iter().rev() {
                self.give_back(step, &mut problems);
            }
            return Err(problems.join("; "));
        }
        Ok(())
    }
}
