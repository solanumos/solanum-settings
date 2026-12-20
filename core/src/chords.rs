use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use solanum_common::run::Limit;
use solanum_common::sway::{self, Binding};
use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::live;

const FILE: &str = "sway/keys.conf";
const NAME: &str = "keys.conf";
const POINTER: [&str; 4] = ["button", "wheel", "drag", "finger"];
const HELD: [&str; 4] = ["Super", "Ctrl", "Alt", "Shift"];
const RELEASE: &str = " (release)";
const LOCKED: &str = " (locked)";
const LEAVES: &str = "mode default";
const LOG: usize = 16 << 20;
const MOST: u64 = 1 << 20;
const PATIENCE: u64 = 10;

struct Written {
    kind: String,
    keys: String,
    flags: String,
    own: bool,
    late: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Yours {
    Changed,
    Added,
}

#[derive(Clone, PartialEq, Eq)]
struct Keys {
    chord: String,
    locked: bool,
    release: bool,
}

pub struct Place {
    unbind: String,
    flags: String,
}

struct Block {
    lines: Range<usize>,
    from: Option<Keys>,
    to: Keys,
}

struct Chain {
    first: Option<Keys>,
    lines: Vec<Range<usize>>,
}

pub fn base(chord: &str) -> &str {
    chord.split(" (").next().unwrap_or(chord)
}

pub fn id(binding: &Binding) -> String {
    let chord = &binding.chord;
    match binding.locked && !chord.ends_with(LOCKED) {
        true => format!("{chord}{LOCKED}"),
        false => chord.clone(),
    }
}

pub fn all() -> Vec<Binding> {
    sway::bindings()
}

pub fn changes(binding: &Binding) -> bool {
    let chord = binding.chord.to_lowercase();
    let pointer = POINTER.iter().any(|word| chord.contains(word));
    !pointer && !binding.command.is_empty() && binding.command != LEAVES
}

fn capital(key: &str) -> String {
    let mut letters = key.chars();
    let first = letters.next();
    first.map_or(String::new(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

fn canon(kind: &str, keys: &str) -> String {
    let mut parts: Vec<&str> = keys.split('+').collect();
    let key = parts.pop().unwrap_or_default();
    let held = parts.iter().map(|part| match *part {
        "Mod4" | "$mod" => "Super",
        "Control" => "Ctrl",
        "Mod1" => "Alt",
        other => other,
    });
    let held: Vec<&str> = held.collect();
    let key = match (kind.ends_with("bindcode"), key.parse::<u32>()) {
        (true, Ok(19)) => "0".to_string(),
        (true, Ok(code @ 10..=18)) => (code - 9).to_string(),
        (true, Ok(49)) => "`".to_string(),
        (true, _) => format!("code {key}"),
        _ if key.starts_with("Super_") => "Super".to_string(),
        _ => capital(key),
    };
    let known = HELD.into_iter().filter(|word| held.contains(word));
    let other = held.iter().copied().filter(|word| !HELD.contains(word));
    let mut words: Vec<&str> = known.chain(other).collect();
    words.push(&key);
    words.join("+")
}

fn flags(said: &str, kind: &str) -> String {
    let words = said.split_whitespace().skip_while(|word| *word != kind);
    let flags = words.skip(1).take_while(|word| word.starts_with("--"));
    let kept = flags.filter(|word| *word != "--no-warn");
    kept.fold(String::new(), |text, flag| text + " " + flag)
}

fn outside_modes(said: &str, kind: &str) -> bool {
    let words = said.split_whitespace().take_while(|word| *word != kind);
    let mode: Vec<&str> = words
        .skip(1)
        .filter(|word| !word.starts_with("--"))
        .map(|word| word.trim_matches(['"', '\'']))
        .collect();
    mode.is_empty() || mode == ["default"]
}

fn read_later(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let later = entries.filter(|entry| {
        let name = entry.file_name();
        let conf = Path::new(&name)
            .extension()
            .is_some_and(|end| end == "conf");
        conf && name.as_encoded_bytes() > NAME.as_bytes()
    });
    let real = later.filter_map(|entry| std::fs::canonicalize(entry.path()).ok());
    real.collect()
}

fn has(flags: &str, flag: &str) -> bool {
    flags.split_whitespace().any(|each| each == flag)
}

impl Keys {
    fn of(binding: &Binding) -> Keys {
        Keys {
            chord: base(&binding.chord).to_string(),
            locked: binding.locked,
            release: binding.chord.contains(RELEASE),
        }
    }

    fn read(kind: &str, keys: &str, flags: &str) -> Keys {
        Keys {
            chord: canon(kind, keys),
            locked: has(flags, "--locked"),
            release: has(flags, "--release"),
        }
    }

    fn line(line: &str, kinds: [&str; 2]) -> Option<Keys> {
        let kind = line.split_whitespace().next()?;
        let kind = kinds.into_iter().find(|each| *each == kind)?;
        let mut words = line.split_whitespace().skip(1);
        let keys = words.find(|word| !word.starts_with("--"))?;
        Some(Keys::read(kind, keys, &flags(line, kind)))
    }
}

struct Reader {
    wanted: Keys,
    mine: Option<PathBuf>,
    later: Vec<PathBuf>,
    past: bool,
    late: Option<String>,
    said: String,
    found: Option<Written>,
}

impl Reader {
    fn file(&mut self, path: &Path) {
        let ours = self.mine.as_deref() == Some(path);
        self.past |= ours;
        let after = !ours && (self.past || self.later.iter().any(|each| each == path));
        let name = path.file_name().filter(|_| after);
        self.late = name.map(|name| name.to_string_lossy().into_owned());
    }

    fn bound(&mut self, before: &str, after: &str) -> Option<()> {
        let kind = before.rsplit(' ').next()?;
        let (keys, _) = after.split_once(" to command `")?;
        let flags = flags(&self.said, kind);
        let known = ["bindsym", "bindcode"].contains(&kind);
        if known && Keys::read(kind, keys, &flags) == self.wanted {
            self.found = Some(Written {
                kind: kind.to_string(),
                keys: keys.to_string(),
                own: outside_modes(&self.said, kind),
                late: self.late.clone(),
                flags,
            });
        }
        Some(())
    }

    fn line(&mut self, line: &str) {
        if let Some((_, path)) = line.split_once("Loading config from ") {
            self.file(Path::new(path));
        } else if let Some((_, text)) = line.split_once("After replacement: ") {
            self.said = text.to_string();
        } else if let Some((before, after)) = line.split_once(" - Bound ") {
            self.bound(before, after);
        }
    }
}

fn config() -> PathBuf {
    paths::package("desktop").join("config")
}

pub fn here() -> bool {
    config().is_file()
}

fn read_by_sway(config: &Path, more: &[&str]) -> Option<String> {
    let config = config.to_string_lossy();
    let output = Limit::secs(PATIENCE)
        .most(LOG)
        .env("WLR_BACKENDS", "headless")
        .env("WLR_LIBINPUT_NO_DEVICES", "1")
        .capture("sway", &[more, &["-C", "-c", &config]].concat());
    Some(output.ok()?.errors())
}

fn refused(block: &str) -> Option<String> {
    let name = format!("settings/keys.{}", std::process::id());
    let trial = paths::runtime().join(name);
    std::fs::create_dir_all(trial.parent()?).ok()?;
    let text = format!("include {}\n{block}", config().display());
    let log = fs::write(&trial, text.as_bytes());
    let log = log.ok().and_then(|()| read_by_sway(&trial, &[]));
    let _ = std::fs::remove_file(&trial);
    let mine = format!(" ({})", trial.display());
    log?.lines().find_map(|line| {
        let (_, said) = line.strip_suffix(&mine)?.split_once("Error on line ")?;
        let (_, why) = said.rsplit_once("': ")?;
        Some(why.to_string())
    })
}

fn written(binding: &Binding) -> Option<Written> {
    let log = read_by_sway(&config(), &["-d"])?;
    let mine = std::fs::canonicalize(paths::yours(FILE)).ok();
    let later = match mine {
        Some(_) => Vec::new(),
        None => read_later(&paths::yours("sway")),
    };
    let mut reader = Reader {
        wanted: Keys::of(binding),
        mine,
        later,
        past: false,
        late: None,
        said: String::new(),
        found: None,
    };
    log.lines().for_each(|line| reader.line(line));
    reader.found
}

fn text() -> Result<String, String> {
    match fs::read_text(&paths::yours(FILE), MOST) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(failed(&error)),
    }
}

fn failed(error: &io::Error) -> String {
    t("Your keys file can't be written: %s", &[error])
}

fn write(text: &str) -> Result<(), String> {
    if text.contains(char::REPLACEMENT_CHARACTER) {
        let odd = "Your keys file holds more than plain text, so it stays as it is";
        return Err(t(odd, &[]));
    }
    let path = paths::yours(FILE);
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    let written = folder.and_then(|()| fs::write(&path, text.as_bytes()));
    written.map_err(|error| failed(&error))
}

fn reload() -> Result<(), String> {
    live::saved(live::now(&["reload".to_string()]))
}

fn append(block: &str) -> Result<(), String> {
    if let Some(why) = refused(block) {
        return Err(t("Sway can't take that: %s", &[&why]));
    }
    let before = text()?;
    let gap = if before.is_empty() || before.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    write(&format!("{before}{gap}{block}"))?;
    reload()
}

fn blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let block = |at: usize| {
        let to = Keys::line(lines[at], ["bindsym", "bindcode"])?;
        let named = at > 0 && lines[at - 1].starts_with("#:");
        let start = at - usize::from(named);
        let before = start.checked_sub(1).filter(|_| named);
        let from = before.and_then(|at| Keys::line(lines[at], ["unbindsym", "unbindcode"]));
        let start = start - usize::from(from.is_some());
        let lines = start..at + 1;
        Some(Block { lines, from, to })
    };
    (0..lines.len()).filter_map(block).collect()
}

fn chain(blocks: &[Block], binding: &Binding) -> Option<Chain> {
    let mut first = Some(Keys::of(binding));
    let mut lines = Vec::new();
    let mut rest = blocks;
    while let Some(wanted) = &first {
        let Some(at) = rest.iter().rposition(|block| block.to == *wanted) else {
            break;
        };
        lines.push(rest[at].lines.clone());
        first = rest[at].from.clone();
        rest = &rest[..at];
    }
    (!lines.is_empty()).then_some(Chain { first, lines })
}

pub fn yours() -> Result<impl Fn(&Binding) -> Option<Yours>, String> {
    let blocks = blocks(&text()?);
    Ok(move |binding: &Binding| {
        let chain = chain(&blocks, binding)?;
        let shipped = chain.first.is_some();
        Some(if shipped {
            Yours::Changed
        } else {
            Yours::Added
        })
    })
}

pub fn undo(all: &[Binding], binding: &Binding) -> Result<(), String> {
    let text = text()?;
    let Some(Chain { first, lines }) = chain(&blocks(&text), binding) else {
        return Err(t("%s isn't in your keys file any more", &[&binding.chord]));
    };
    if let Some(Keys { chord, .. }) = first {
        if let Some(other) = taken(all, Some(binding), &chord) {
            let words = "%s runs %s now. Change that one first";
            return Err(t(words, &[&chord, &other]));
        }
    }
    let gone = |at: usize| lines.iter().any(|lines| lines.contains(&at));
    let kept = text.lines().enumerate().filter(|(at, _)| !gone(*at));
    let kept: Vec<&str> = kept.map(|(_, line)| line).chain([""]).collect();
    write(&kept.join("\n"))?;
    reload()
}

pub fn taken(all: &[Binding], own: Option<&Binding>, chord: &str) -> Option<String> {
    let locked = own.is_some_and(|binding| binding.locked);
    let mut others = all.iter().filter(|each| Some(*each) != own);
    let other = others.find(|each| each.locked == locked && base(&each.chord) == chord);
    other.map(|each| each.name.clone())
}

pub fn fits(chord: &str) -> Result<String, String> {
    let mut parts: Vec<&str> = chord.split('+').collect();
    let key = capital(parts.pop().unwrap_or_default());
    let there = |word: &&str| parts.iter().any(|part| part.eq_ignore_ascii_case(word));
    let held: Vec<&str> = HELD.into_iter().filter(there).collect();
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    if key.is_empty() || !key.bytes().all(plain) || held.len() != parts.len() {
        return Err(t("%s isn't keys such as Super+Shift+G", &[&chord]));
    }
    let number = key.strip_prefix('F');
    let function = number.is_some_and(|number| number.parse::<u8>().is_ok());
    let alone = function || key.starts_with("XF86") || key == "Print";
    if !alone && held.iter().all(|word| *word == "Shift") {
        return Err(t("Hold Super, Ctrl or Alt with it", &[]));
    }
    let words: Vec<&str> = held.into_iter().chain([key.as_str()]).collect();
    Ok(words.join("+"))
}

pub fn place(binding: &Binding) -> Result<Place, String> {
    let written = written(binding).ok_or_else(|| {
        let lost = "Sway doesn't say where %s comes from, so it stays as it is";
        t(lost, &[&binding.chord])
    })?;
    if !written.own {
        return Err(t("Keys inside a mode don't change here", &[]));
    }
    if let Some(file) = written.late {
        let late = "Sway reads %s after your keys file, so this key doesn't change here";
        return Err(t(late, &[&file]));
    }
    Ok(Place {
        unbind: format!("un{}{} {}", written.kind, written.flags, written.keys),
        flags: written.flags,
    })
}

pub fn change(binding: &Binding, place: &Place, chord: &str) -> Result<(), String> {
    let Place { unbind, flags } = place;
    let Binding { name, command, .. } = binding;
    append(&format!(
        "{unbind}\n#: {name}\nbindsym --no-warn{flags} {chord} {command}\n"
    ))
}

fn quoted(command: &str) -> Option<String> {
    let command = command.replace('\\', "\\\\");
    if !command.contains([';', ',', '{', '}', '"', '\'']) {
        return Some(command);
    }
    let mut marks = ['"', '\''].into_iter();
    let mark = marks.find(|mark| !command.contains(*mark))?;
    Some(format!("{mark}{command}{mark}"))
}

pub fn add(name: &str, command: &str, chord: &str) -> Result<(), String> {
    let both = "Sway can't take both kinds of quotes in one command: put it in a script";
    let command = quoted(command).ok_or_else(|| t(both, &[]))?;
    append(&format!(
        "#: {name}\nbindsym --no-warn --no-repeat {chord} exec {command}\n"
    ))
}
