use std::collections::BTreeMap;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use solanum_common::events::{Event, Kind};
use solanum_common::words::t;
use solanum_common::{fs, log};

use crate::clock;
use crate::here::on_path;
use crate::job::Call;

pub mod find;
mod live;
pub mod pack;
pub mod place;
pub mod runs;

use find::{Found, Kept as Way};
use pack::{About, Carried};
use place::{Places, Plan, Step};
use runs::Commands;

const OWN: &str = ".config/solanum";
const RESET: &str = ".local/share/solanum/reset";
const RESETTER: &str = "solanum-reset";
const RECORD: &str = "record.json";
const LOCK: &str = ".lock";
const NEXT: &str = "next";
const HOME: &str = "home";
const TRIES: u32 = 100;
const NAMED: usize = 12;
const DESKTOP: [&str; 2] = ["sway", "env.d"];

type Look = BTreeMap<String, String>;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct Record {
    pub at: i64,
    pub tools: Vec<String>,
    pub moved: Vec<String>,
    pub units: Vec<String>,
    pub theme: String,
    pub settings: Vec<[String; 3]>,
    pub replaced: bool,
}

pub struct Kept {
    pub folder: PathBuf,
    _lock: File,
}

fn failed(folder: &Path) -> impl Fn(io::Error) -> String {
    move |error| t("%s can't be written: %s", &[&folder.display(), &error])
}

fn yours(folder: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder)
}

fn stamp(at: i64) -> String {
    let parts = clock::local(at);
    format!(
        "{:04}-{:02}-{:02}-{:02}{:02}{:02}",
        parts.tm_year + 1900,
        parts.tm_mon + 1,
        parts.tm_mday,
        parts.tm_hour,
        parts.tm_min,
        parts.tm_sec
    )
}

fn unfinished(reset: &Path) {
    let entries = std::fs::read_dir(reset).into_iter().flatten().flatten();
    for folder in entries.map(|entry| entry.path()) {
        let ours = folder.join(NEXT).is_dir();
        if ours && folder.join(RECORD).symlink_metadata().is_err() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

impl Kept {
    pub fn start(home: &Path, at: i64) -> Result<Kept, String> {
        let reset = home.join(RESET);
        let lock = yours(&reset).and_then(|()| {
            OpenOptions::new()
                .create(true)
                .append(true)
                .mode(0o600)
                .open(reset.join(LOCK))
        });
        let lock = lock.map_err(failed(&reset))?;
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(t("A reset is running, so nothing changed", &[]));
        }
        unfinished(&reset);
        for copy in 1..=TRIES {
            let name = match copy {
                1 => stamp(at),
                _ => format!("{}-{copy}", stamp(at)),
            };
            let folder = reset.join(name);
            match DirBuilder::new().mode(0o700).create(&folder) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                done => done.map_err(failed(&folder))?,
            }
            let _lock = lock;
            return Ok(Kept { folder, _lock });
        }
        Err(t("%s is full", &[&reset.display()]))
    }

    pub fn next(&self) -> PathBuf {
        self.folder.join(NEXT)
    }

    pub fn aside(&self) -> PathBuf {
        self.folder.join(HOME).join(OWN)
    }

    pub fn note(&self, record: &Record) -> Result<(), String> {
        let path = self.folder.join(RECORD);
        let text = serde_json::to_vec_pretty(record).map_err(|error| error.to_string())?;
        fs::install(&path, &text, 0o600).map_err(failed(&path))
    }

    fn failed(&self, why: String) -> String {
        if !holds(&self.folder.join(HOME)) {
            self.forget();
            return why;
        }
        let words = "%s; what was yours is in %s";
        t(words, &[&why, &self.folder.display()])
    }

    pub fn forget(&self) {
        if let Err(error) = std::fs::remove_dir_all(&self.folder) {
            log::warn(format_args!("{} stays: {error}", self.folder.display()));
        }
    }
}

pub fn holds(folder: &Path) -> bool {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.into_iter().any(|entry| {
        let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        !folder || holds(&entry.path())
    })
}

pub fn root(home: &Path) -> Result<PathBuf, String> {
    let root = home.join(OWN);
    let linked = |path: &&Path| {
        let info = path.symlink_metadata();
        info.is_ok_and(|info| info.file_type().is_symlink())
    };
    let config = home.join(".config");
    match [root.as_path(), config.as_path()]
        .iter()
        .find(|path| linked(path))
    {
        Some(link) => {
            let words = "%s is a link, and settings are loaded only into a folder of its own";
            Err(t(words, &[&link.display()]))
        }
        None => Ok(root),
    }
}

pub fn tools(plan: &Plan) -> Vec<String> {
    let tool = |top: &str| match DESKTOP.contains(&top) {
        true => "desktop".to_string(),
        false => top.to_string(),
    };
    let mut tools: Vec<String> = plan.tops().into_iter().map(tool).collect();
    tools.sort();
    tools.dedup();
    tools
}

pub fn put_in(kept: &Kept, root: &Path, steps: &[Step], record: &Record) -> Result<(), String> {
    let moved = steps.iter().filter(|step| step.old || step.whole);
    let record = Record {
        moved: moved.map(|step| format!("{OWN}/{}", step.path)).collect(),
        ..record.clone()
    };
    let places = Places {
        root: root.to_path_buf(),
        staged: kept.next(),
        aside: kept.aside(),
    };
    std::fs::create_dir_all(root).map_err(failed(root))?;
    kept.note(&record)?;
    places.apply(steps)
}

fn whole<'a>(words: &str, paths: impl Iterator<Item = &'a String>) -> Option<String> {
    let paths: Vec<&str> = paths.map(String::as_str).collect();
    (!paths.is_empty()).then(|| t(words, &[&paths.len(), &paths.join(", ")]))
}

fn named(words: &str, paths: &[String]) -> Option<String> {
    let shown: Vec<&str> = paths.iter().take(NAMED).map(String::as_str).collect();
    let more = paths.len().saturating_sub(NAMED);
    let shown = match more {
        0 => shown.join(", "),
        more => t("%s and %d more", &[&shown.join(", "), &more]),
    };
    (!paths.is_empty()).then(|| t(words, &[&paths.len(), &shown]))
}

fn say(call: &Call, kind: Kind, words: &str) {
    (call.talk.say)(Event::new(kind, words));
}

pub fn without_missing(
    carried: &mut Carried,
    staged: &Path,
    there: impl Fn(&Path) -> bool,
) -> Vec<String> {
    let missing = carried.kept.iter().filter(|(_, way)| match way {
        Way::Link(target) => !there(target),
        Way::File(_) => false,
    });
    let missing: Vec<String> = missing.map(|(rel, _)| rel.clone()).collect();
    for rel in &missing {
        carried.kept.remove(rel);
        let _ = std::fs::remove_file(staged.join(rel));
    }
    missing
}

fn told(call: &Call, loading: &Loading) {
    let (plan, about) = (&loading.plan, &loading.carried.about);
    let when = t("Saved on %s", &[&clock::day(about.at)]);
    let from = [about.system.as_str(), when.as_str()];
    let from: Vec<&str> = from.into_iter().filter(|word| !word.is_empty()).collect();
    let mut lines = vec![from.join(", ")];
    lines.extend(named("Changed (%d): %s", &plan.changed));
    lines.extend(named("New (%d): %s", &plan.new));
    lines.extend(named(
        "Put aside, as they aren't in it (%d): %s",
        &plan.aside,
    ));
    let left: Vec<String> = loading.here.left.iter().cloned().collect();
    lines.extend(named("Left as they are (%d): %s", &left));
    let words = "Left out, as what they turn on isn't installed here (%d): %s";
    lines.extend(named(words, &loading.missing));
    let shown = loading.commands.shown.iter().map(|(rel, _)| rel);
    let words = match loading.with_commands {
        true => "Loaded too, though they may run commands (%d): %s",
        false => "Left out, as they may run commands (%d): %s",
    };
    lines.extend(whole(words, shown));
    let words = "Left out, as they may run commands and can't be shown whole (%d): %s";
    lines.extend(whole(words, loading.commands.unshown.iter()));
    if live::changes_theme(&loading.before, about) {
        lines.push(t("The theme becomes %s", &[&about.theme]));
    }
    say(call, Kind::Text, &lines.join("\n"));
}

pub fn commands_question(commands: &Commands) -> String {
    let words = "%d of these files may run commands on this computer, so they stay out, and yours stay as they are, unless you load them too. This is all that's in them:";
    let mut lines = vec![t(words, &[&commands.shown.len()])];
    for (rel, held) in &commands.shown {
        lines.push(String::new());
        lines.push(rel.clone());
        lines.extend(held.iter().map(|line| format!("    {line}")));
    }
    lines.join("\n")
}

pub fn leave<'a>(
    here: &mut Found,
    carried: &mut Carried,
    staged: &Path,
    rels: impl Iterator<Item = &'a String>,
) -> Result<(), String> {
    for rel in rels {
        if carried.kept.remove(rel).is_some() {
            let path = staged.join(rel);
            std::fs::remove_file(&path).map_err(failed(&path))?;
        }
        if here.kept.remove(rel).is_some() {
            here.left.insert(rel.clone());
        }
    }
    Ok(())
}

pub fn without_commands(
    here: &mut Found,
    carried: &mut Carried,
    commands: &Commands,
    staged: &Path,
    root: &Path,
) -> Result<(), String> {
    let shown = commands.shown.iter().map(|(rel, _)| rel);
    leave(here, carried, staged, shown)?;
    let replaced = |rel: &String| carried.kept.contains_key(rel);
    let mine = here.kept.iter().filter(|(rel, _)| !replaced(rel));
    let mine = mine.filter(|(rel, kept)| !runs::harmless(rel, kept, &root.join(rel)));
    let mine: Vec<String> = mine.map(|(rel, _)| rel.clone()).collect();
    leave(here, carried, staged, mine.iter())
}

fn or_stopped(call: &Call, why: String) -> Result<(), String> {
    if !(call.talk.stopped)() {
        return Err(why);
    }
    say(call, Kind::Skip, &t("Stopped, so nothing changed", &[]));
    Ok(())
}

pub fn save(call: &Call, home: &Path, to: &Path) -> Result<(), String> {
    call.busy(&t("Gathering your settings", &[]));
    let root = home.join(OWN);
    let found = find::found(&root, &find::stays());
    let at = clock::now();
    let about = About {
        at,
        ..live::about()
    };
    let to = free(to, at)?;
    if let Err(why) = pack::write(&root, &found, &about, &to, call.talk.stopped) {
        return or_stopped(call, why);
    }
    let secret = "Left out, as they may hold a password or a key, or can't be read (%d): %s";
    let odd = "Left out, as they aren't text that can be looked through (%d): %s";
    let left = [
        whole(secret, found.left.difference(&found.odd)),
        whole(odd, found.odd.iter()),
    ];
    for words in left.iter().flatten() {
        say(call, Kind::Text, words);
    }
    let words = t("Your settings are in %s", &[&to.display()]);
    say(call, Kind::Ok, &words);
    Ok(())
}

fn free(to: &Path, at: i64) -> Result<PathBuf, String> {
    if !to.is_dir() {
        return match to.symlink_metadata().is_ok() {
            true => Err(t("%s is there already", &[&to.display()])),
            false => Ok(to.to_path_buf()),
        };
    }
    let day = stamp(at).chars().take(10).collect::<String>();
    let name = |copy: u32| match copy {
        1 => format!("solanum-settings-{day}.tar"),
        _ => format!("solanum-settings-{day}-{copy}.tar"),
    };
    let mut paths = (1..=TRIES).map(|copy| to.join(name(copy)));
    let free = paths.find(|path| path.symlink_metadata().is_err());
    free.ok_or_else(|| t("%s is full", &[&to.display()]))
}

struct Loading {
    root: PathBuf,
    here: Found,
    carried: Carried,
    missing: Vec<String>,
    commands: Commands,
    with_commands: bool,
    plan: Plan,
    kept: Kept,
    before: About,
}

impl Loading {
    fn begin(call: &Call, home: &Path, from: &Path) -> Result<Loading, String> {
        let root = root(home)?;
        let stays = find::stays();
        let kept = Kept::start(home, clock::now())?;
        let staged = kept.next();
        let read = pack::read(from, &staged, &stays, call.talk.stopped);
        let mut carried = read.inspect_err(|_| kept.forget())?;
        let missing = without_missing(&mut carried, &staged, Path::exists);
        let mut here = find::found(&root, &stays);
        let commands = {
            let now = place::Side(&root, &here);
            runs::commands(&mut carried, &staged, |rel, next| {
                now.holds(rel, next, &staged)
            })
        };
        let unshown = commands.unshown.iter();
        leave(&mut here, &mut carried, &staged, unshown).inspect_err(|_| kept.forget())?;
        Ok(Loading {
            before: live::about(),
            plan: Plan::default(),
            with_commands: false,
            commands,
            missing,
            root,
            here,
            carried,
            kept,
        })
    }

    fn settled(&mut self, call: &Call) -> Result<bool, String> {
        let staged = self.kept.next();
        if !self.commands.shown.is_empty() {
            let choices = [("without", "Leave them out"), ("with", "Load them too")];
            let question = commands_question(&self.commands);
            let Some(chosen) = call.pick(&question, &choices) else {
                return Ok(false);
            };
            self.with_commands = chosen == "with";
        }
        if !self.with_commands && !self.commands.shown.is_empty() {
            let (here, carried) = (&mut self.here, &mut self.carried);
            without_commands(here, carried, &self.commands, &staged, &self.root)?;
        }
        self.plan = place::plan(&self.root, &self.here, &staged, &self.carried);
        Ok(true)
    }

    fn dropped(&self, call: &Call) {
        self.kept.forget();
        say(call, Kind::Skip, &t("Nothing changed", &[]));
    }

    fn agreed(&self, call: &Call) -> bool {
        told(call, self);
        let question = "Load these settings? What's yours now is put aside first";
        call.pick(&t(question, &[]), &[("load", "Load")]).is_some()
    }

    fn finish(&self, call: &Call) -> Result<(), String> {
        call.busy(&t("Putting them in place", &[]));
        let steps = self.plan.steps(&self.here, &self.carried);
        let tools = tools(&self.plan);
        let record = Record {
            at: clock::now(),
            tools: tools.clone(),
            theme: self.before.theme.clone(),
            settings: live::settings(),
            ..Record::default()
        };
        put_in(&self.kept, &self.root, &steps, &record)?;
        let problems = live::follow(&self.before, &self.carried.about, &tools);
        for problem in &problems {
            say(call, Kind::Warn, problem);
        }
        Ok(())
    }
}

pub fn load(call: &Call, home: &Path, from: &Path) -> Result<(), String> {
    call.busy(&t("Reading %s", &[&from.display()]));
    let mut loading = match Loading::begin(call, home, from) {
        Ok(loading) => loading,
        Err(why) => return or_stopped(call, why),
    };
    let settled = loading.settled(call);
    if !settled.inspect_err(|_| loading.kept.forget())? {
        loading.dropped(call);
        return Ok(());
    }
    if loading.plan.empty() && !live::changes(&loading.before, &loading.carried.about) {
        loading.kept.forget();
        let words = "Nothing to change: your settings are the file's already";
        say(call, Kind::Ok, &t(words, &[]));
        return Ok(());
    }
    if !loading.agreed(call) {
        loading.dropped(call);
        return Ok(());
    }
    if let Err(why) = loading.finish(call) {
        return Err(loading.kept.failed(why));
    }
    let _ = std::fs::remove_dir_all(loading.kept.next());
    let words = match on_path(RESETTER) {
        true => "Your settings are loaded; the ones from before are a click away, under Reset",
        false => "Your settings are loaded; the ones from before are in %s",
    };
    say(call, Kind::Ok, &t(words, &[&loading.kept.folder.display()]));
    Ok(())
}
