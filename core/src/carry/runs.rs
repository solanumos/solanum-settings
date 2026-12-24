use std::collections::BTreeSet;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use serde_json::Value;
use solanum_common::theme::Theme;

use super::find::{Kept, shipped, text};
use super::pack::Carried;
use crate::dunst;

const SETTINGS: [&str; 20] = [
    "bar/calendar.conf",
    "bar/focus.conf",
    "bar/weather.conf",
    "clipboard/clipboard.conf",
    "desktop/dock.conf",
    "desktop/edges.conf",
    "desktop/place.conf",
    "idle/idle.conf",
    "lock/lock.conf",
    "screen-saver/screen-saver.conf",
    "screen-saver/text.txt",
    "settings/daylight.conf",
    "settings/focus.conf",
    "settings/night.conf",
    "settings/power.conf",
    "settings/quiet.conf",
    "settings/region.conf",
    "themes/follow.conf",
    "wallpaper/wallpaper.conf",
    "wellbeing/wellbeing.conf",
];
const LOOKS: [&str; 15] = [
    "css", "flac", "jpeg", "jpg", "m4v", "mkv", "mov", "mp3", "mp4", "oga", "ogg", "png", "wav",
    "webm", "webp",
];
const BACKUP: &str = "backup/backup.conf";
const PLACE: &str = "location";
const BAR: &str = "bar/config.jsonc";
const BARS: &str = "/usr/share/solanum/bar";
const LANGUAGES: &str = "screenshot/languages";
const KEYS: [&str; 6] = [
    "clock",
    "format",
    "interval",
    "modules-center",
    "modules-left",
    "modules-right",
];
const THEMED: [&str; 2] = ["btop.theme", "chromium.theme"];
const RUNS: u32 = 0o111;
const LONGEST: usize = 64 * 1024;
const TOGETHER: usize = 256 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commands {
    pub shown: Vec<(String, Vec<String>)>,
    pub unshown: BTreeSet<String>,
}

pub fn unseen(letter: char) -> bool {
    let marks = "\u{61c}\u{200b}\u{200e}\u{200f}\u{2060}\u{feff}";
    let turns = ('\u{2028}'..='\u{202e}').contains(&letter);
    let apart = ('\u{2066}'..='\u{2069}').contains(&letter);
    let tags = ('\u{e0000}'..='\u{e007f}').contains(&letter);
    letter.is_control() || turns || apart || tags || marks.contains(letter)
}

fn option(rel: &str, target: &Path) -> bool {
    let folder = target.parent().unwrap_or(target);
    let end = |end: &str| {
        let name = target.extension().is_some_and(|own| own == end);
        name && rel.ends_with(&format!(".{end}"))
    };
    let from = |name: &str| folder.ends_with(name) && shipped(target);
    match rel.split('/').collect::<Vec<_>>()[..] {
        ["sway", _] => from("options") && end("conf"),
        ["bar", "options", _] => from("options") && end("jsonc"),
        ["bar", "side", _] => from("side") && end("jsonc"),
        _ => rel == BAR && folder == Path::new(BARS) && end("jsonc"),
    }
}

fn bar_ok(value: &Value) -> bool {
    match value {
        Value::Object(all) => all.iter().all(|(key, value)| match key.as_str() {
            "include" => {
                let all = value.as_array();
                let ours = |path: &Value| path.as_str().is_some_and(|path| shipped(path.as_ref()));
                all.is_some_and(|all| all.iter().all(ours))
            }
            key => KEYS.contains(&key) && bar_ok(value),
        }),
        Value::Array(all) => all.iter().all(bar_ok),
        _ => true,
    }
}

fn as_settings_writes_it(text: &str) -> bool {
    let value = serde_json::from_str::<Value>(text);
    value.is_ok_and(|value| format!("{value:#}\n") == text && bar_ok(&value))
}

fn theme_ok(text: &str) -> bool {
    let plain = |text: &str| {
        text.chars()
            .all(|letter| letter.is_alphanumeric() || " #.,_-+&()".contains(letter))
    };
    let fine = |theme: Theme| {
        let keys = theme.keys();
        keys.iter()
            .all(|key| plain(key) && theme.value(key).is_none_or(plain))
    };
    Theme::parse(text).is_ok_and(fine)
}

fn here_only(text: &str) -> bool {
    let places = text.lines().filter_map(|line| line.split_once('='));
    let mut places = places.filter(|(key, _)| key.trim() == PLACE);
    places.all(|(_, place)| place.trim().is_empty() || place.trim().starts_with('/'))
}

fn languages_ok(text: &str) -> bool {
    let plain = |letter: char| letter.is_ascii_alphanumeric() || "_+\n".contains(letter);
    text.chars().all(plain)
}

fn harmless_text(rel: &str) -> Option<fn(&str) -> bool> {
    match rel.split('/').collect::<Vec<_>>()[..] {
        ["bar", "options", name] if name.ends_with(".jsonc") => Some(as_settings_writes_it),
        ["themes", _, "theme.toml"] => Some(theme_ok),
        ["themes", _, name] if THEMED.contains(&name) => Some(|_| true),
        _ => match rel {
            BAR => Some(as_settings_writes_it),
            BACKUP => Some(here_only),
            LANGUAGES => Some(languages_ok),
            dunst::FILE => Some(dunst::as_settings_writes_it),
            _ => None,
        },
    }
}

pub fn harmless(rel: &str, kept: &Kept, path: &Path) -> bool {
    if let Kept::Link(target) = kept {
        return option(rel, target);
    }
    let end = rel.rsplit_once('.').map_or("", |(_, end)| end);
    if SETTINGS.contains(&rel) || LOOKS.contains(&end.to_lowercase().as_str()) {
        return true;
    }
    harmless_text(rel).is_some_and(|fine| text(path).is_some_and(|text| fine(&text)))
}

pub fn shown(kept: &Kept, path: &Path) -> Option<Vec<String>> {
    let text = match kept {
        Kept::Link(target) => format!("→ {}", target.display()),
        Kept::File(_) => text(path).filter(|text| text.len() <= LONGEST)?,
    };
    let odd = |letter: char| unseen(letter) && letter != '\t';
    if text.lines().any(|line| line.contains(odd)) {
        return None;
    }
    let lines = text.lines().map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words.join(" ")
    });
    Some(lines.filter(|line| !line.is_empty()).collect())
}

fn calm(kept: &mut Kept, path: &Path) -> bool {
    let Kept::File(mode) = kept else {
        return true;
    };
    *mode &= !RUNS;
    std::fs::set_permissions(path, Permissions::from_mode(*mode)).is_ok()
}

pub fn commands(
    carried: &mut Carried,
    staged: &Path,
    same: impl Fn(&str, &Kept) -> bool,
) -> Commands {
    let mut found = Commands::default();
    let mut whole = 0;
    for (rel, kept) in &mut carried.kept {
        let path = staged.join(rel);
        if same(rel, kept) || (harmless(rel, kept, &path) && calm(kept, &path)) {
            continue;
        }
        let lines = shown(kept, &path);
        whole += lines.iter().flatten().map(String::len).sum::<usize>();
        match lines.filter(|_| whole <= TOGETHER) {
            Some(lines) => found.shown.push((rel.clone(), lines)),
            None => drop(found.unshown.insert(rel.clone())),
        }
    }
    found
}
