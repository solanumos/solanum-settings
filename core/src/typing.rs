use std::io;
use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::words::t;

use crate::{computer, data, outside, units};

pub const UNIT: &str = "solanum-typing.service";
const PROGRAM: &str = "/usr/bin/fcitx5";
const ENGINES: &str = "/usr/share/fcitx5/inputmethod";
const PROFILE: &str = "fcitx5/profile";
const FIRST: &str = "Groups/0";
const SECOND: &str = "Groups/1";
const ITEMS: &str = "Groups/0/Items/";
const KEYBOARD: &str = "keyboard-";
const PATIENCE: u64 = 10;
const MOST: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Engine {
    pub id: &'static str,
    pub label: &'static str,
    pub package: &'static str,
    pub letters: &'static str,
}

pub const ALL: [Engine; 3] = [
    Engine {
        id: "pinyin",
        label: "Chinese, by Pinyin",
        package: "fcitx5-chinese-addons",
        letters: "zh-cn",
    },
    Engine {
        id: "mozc",
        label: "Japanese, by Mozc",
        package: "fcitx5-mozc",
        letters: "ja",
    },
    Engine {
        id: "hangul",
        label: "Korean, by Hangul",
        package: "fcitx5-hangul",
        letters: "ko",
    },
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub layout: String,
    pub ways: Vec<String>,
}

fn sections(text: &str) -> Vec<&str> {
    let lines = text.lines().map(str::trim);
    lines
        .filter_map(|line| line.strip_prefix('[')?.strip_suffix(']'))
        .collect()
}

pub fn read(text: &str) -> Option<Profile> {
    let names = sections(text);
    if names.iter().any(|name| *name == SECOND) {
        return None;
    }
    let value = |title: &str, key: &str| {
        let section = data::section(text, &format!("[{title}]"));
        section.get(key).copied().unwrap_or_default().to_string()
    };
    let items = names.iter().filter(|name| name.starts_with(ITEMS));
    Some(Profile {
        layout: value(FIRST, "Default Layout"),
        ways: items.map(|name| value(name, "Name")).collect(),
    })
}

impl Profile {
    pub fn text(&self) -> String {
        let usual = self.ways.iter().find(|way| !way.starts_with(KEYBOARD));
        let usual = usual.or(self.ways.first()).cloned().unwrap_or_default();
        let head = format!(
            "[{FIRST}]\nName=Default\nDefault Layout={}\nDefaultIM={usual}\n",
            self.layout
        );
        let items = self.ways.iter().enumerate();
        let items = items.map(|(at, way)| format!("\n[{ITEMS}{at}]\nName={way}\nLayout=\n"));
        format!(
            "{head}{}\n[GroupOrder]\n0=Default\n",
            items.collect::<String>()
        )
    }

    pub fn turned(&self, id: &str, on: bool) -> Profile {
        let mut ways = self.ways.clone();
        ways.retain(|way| way != id);
        if !ways.iter().any(|way| way.starts_with(KEYBOARD)) {
            ways.insert(0, format!("{KEYBOARD}{}", self.layout));
        }
        if on {
            ways.push(id.to_string());
        }
        Profile {
            layout: self.layout.clone(),
            ways,
        }
    }

    fn typed(&self) -> bool {
        self.ways.iter().any(|way| !way.starts_with(KEYBOARD))
    }
}

impl Engine {
    pub fn installed(&self) -> bool {
        let file = Path::new(ENGINES).join(format!("{}.conf", self.id));
        Path::new(PROGRAM).exists() && file.is_file()
    }

    pub fn has_letters(&self) -> bool {
        let wanted = format!(":lang={}", self.letters);
        let fonts = outside::run_within(PATIENCE, "fc-list", &[&wanted, "family"]);
        fonts.map_or(true, |fonts| !fonts.text().trim().is_empty())
    }
}

fn path() -> PathBuf {
    data::config().join(PROFILE)
}

fn layout() -> String {
    let first = |key: &str| {
        let value = computer::keyboard(key).unwrap_or_default();
        value.split(',').next().unwrap_or_default().to_string()
    };
    match (first("XKBLAYOUT").as_str(), first("XKBVARIANT").as_str()) {
        ("", _) => "us".to_string(),
        (layout, "") => layout.to_string(),
        (layout, variant) => format!("{layout}-{variant}"),
    }
}

fn now() -> Result<Profile, String> {
    let usual = Profile {
        layout: layout(),
        ways: Vec::new(),
    };
    match fs::read_text(&path(), MOST) {
        Ok(text) => {
            let words = "fcitx5 has groups of your own, so change them in its own settings";
            read(&text).ok_or_else(|| t(words, &[]))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(usual),
        Err(error) => Err(t("%s couldn't be read: %s", &[&path().display(), &error])),
    }
}

pub fn on(engine: &Engine) -> Result<bool, String> {
    Ok(units::enabled(UNIT) && now()?.ways.iter().any(|way| way == engine.id))
}

pub fn turn(engine: &Engine, on: bool) -> Result<(), String> {
    let profile = now()?.turned(engine.id, on);
    units::stop(UNIT)?;
    let path = path();
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| fs::write(&path, profile.text().as_bytes()))
        .map_err(|error| t("%s couldn't be changed: %s", &[&path.display(), &error]))?;
    match profile.typed() {
        true => units::enable(UNIT).and_then(|()| units::restart(UNIT)),
        false => units::disable(UNIT),
    }
}
