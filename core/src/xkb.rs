use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::computer::{self, SWITCHES};
use crate::lines;
use crate::live;
use crate::outside::why;

const FILE: &str = "sway/input.conf";
const LINE: &str = "input type:keyboard xkb_options \"%s\"";
const SESSION: &str = ". /usr/share/solanum/desktop/keyboard.sh
printf '%s\\n%s\\n' \"$XKB_DEFAULT_LAYOUT\" \"$XKB_DEFAULT_OPTIONS\"";
const PATIENCE: u64 = 10;

pub struct Use {
    pub choice: &'static str,
    option: &'static str,
    key: &'static str,
}

pub struct Family {
    pub label: &'static str,
    usual: &'static str,
    start: &'static str,
    uses: &'static [Use],
}

const fn one(choice: &'static str, option: &'static str, key: &'static str) -> Use {
    Use {
        choice,
        option,
        key,
    }
}

const RIGHT_ALT: &str = "Right Alt";
const RIGHT_CTRL: &str = "Right Ctrl";
const RIGHT_SUPER: &str = "Right Super";
const MENU: &str = "Menu";
const CAPS: &str = "Caps Lock";

pub static SWITCH: Family = Family {
    label: "Switch layouts with",
    usual: "alt-shift",
    start: SWITCHES,
    uses: &[
        one("alt-shift", computer::SWITCH, ""),
        one("ctrl-shift", "grp:ctrl_shift_toggle", ""),
        one("shifts", "grp:shifts_toggle", ""),
        one("caps", "grp:caps_toggle", CAPS),
        one("right-alt", "grp:toggle", RIGHT_ALT),
        one("right-ctrl", "grp:rctrl_toggle", RIGHT_CTRL),
    ],
};

pub static CAPS_LOCK: Family = Family {
    label: "Caps Lock key",
    usual: "caps",
    start: "caps:",
    uses: &[
        one("ctrl", "ctrl:nocaps", CAPS),
        one("esc", "caps:escape", CAPS),
        one("off", "caps:none", CAPS),
    ],
};

pub static COMPOSE: Family = Family {
    label: "Compose key",
    usual: "off",
    start: "compose:",
    uses: &[
        one("right-alt", "compose:ralt", RIGHT_ALT),
        one("right-ctrl", "compose:rctrl", RIGHT_CTRL),
        one("menu", "compose:menu", MENU),
        one("right-super", "compose:rwin", RIGHT_SUPER),
        one("caps", "compose:caps", CAPS),
    ],
};

pub static THIRD: Family = Family {
    label: "Alternate characters key",
    usual: "layout",
    start: "lv3:",
    uses: &[
        one("right-alt", "lv3:ralt_switch", RIGHT_ALT),
        one("right-ctrl", "lv3:switch", RIGHT_CTRL),
        one("menu", "lv3:menu_switch", MENU),
        one("right-super", "lv3:rwin_switch", RIGHT_SUPER),
        one("caps", "lv3:caps_switch", CAPS),
    ],
};

pub static MODIFIERS: Family = Family {
    label: "Ctrl, Alt and Super",
    usual: "normal",
    start: "altwin:",
    uses: &[
        one("alt-super", "altwin:swap_alt_win", ""),
        one("ctrl-alt", "ctrl:swap_lalt_lctl", ""),
        one("ctrl-super", "ctrl:swap_lwin_lctl", ""),
    ],
};

static FAMILIES: [&Family; 5] = [&SWITCH, &COMPOSE, &THIRD, &CAPS_LOCK, &MODIFIERS];

struct Session {
    several: bool,
    options: Vec<String>,
}

fn split(options: &str) -> Vec<String> {
    let options = options.split(',').map(str::trim);
    let options = options.filter(|option| !option.is_empty());
    options.map(str::to_string).collect()
}

fn session() -> Result<Session, String> {
    let names = ["XKB_DEFAULT_LAYOUT", "XKB_DEFAULT_OPTIONS"];
    let limit = names
        .iter()
        .fold(Limit::secs(PATIENCE), |limit, name| limit.env(name, ""));
    let output = limit
        .capture("sh", &["-c", SESSION])
        .map_err(|error| t("%s didn't run: %s", &[&"sh", &error]))?;
    if !output.ok() {
        return Err(why("sh", &output));
    }
    let text = output.text();
    let mut lines = text.lines();
    let several = lines.next().unwrap_or_default().contains(',');
    let options = split(lines.next().unwrap_or_default());
    let options = lines::value(FILE, LINE).map_or(options, |yours| split(&yours));
    Ok(Session { several, options })
}

fn keep(session: &Session, mut options: Vec<String>) -> Result<(), String> {
    let switches = |option: &String| option.starts_with(SWITCHES);
    if !session.several {
        options.retain(|option| !switches(option));
    } else if !options.iter().any(switches) {
        options.insert(0, computer::SWITCH.to_string());
    }
    let options = options.join(",");
    lines::set(FILE, LINE, &options)?;
    live::now(&[LINE.replace("%s", &options)])
}

pub fn settle() -> Result<(), String> {
    if lines::value(FILE, LINE).is_none() {
        return Ok(());
    }
    let now = session()?;
    keep(&now, now.options.clone())
}

impl Family {
    fn used<'a>(&'a self, options: &[String]) -> Option<&'a Use> {
        let there = |each: &&Use| options.iter().any(|option| option == each.option);
        self.uses.iter().find(there)
    }

    fn ours(&self, option: &str) -> bool {
        option.starts_with(self.start) || self.uses.iter().any(|each| each.option == option)
    }

    fn other(&self, options: &[String], key: &str) -> Option<&'static Family> {
        let others = FAMILIES
            .into_iter()
            .filter(|family| !std::ptr::eq(*family, self));
        let uses = |family: &&Family| {
            let used = family.used(options);
            used.is_some_and(|each| !key.is_empty() && each.key == key)
        };
        others.into_iter().find(uses)
    }

    fn session(&self) -> Result<Session, String> {
        let now = session()?;
        if std::ptr::eq(self, &SWITCH) && !now.several {
            return Err(t("With one layout there's nothing to switch", &[]));
        }
        Ok(now)
    }

    pub fn get(&self) -> Result<String, String> {
        let now = self.session()?;
        if let Some(used) = self.used(&now.options) {
            return Ok(used.choice.to_string());
        }
        let other = now.options.into_iter().find(|option| self.ours(option));
        Ok(other.unwrap_or_else(|| self.usual.to_string()))
    }

    pub fn set(&self, choice: &str) -> Result<(), String> {
        let now = self.session()?;
        let wanted = self.uses.iter().find(|each| each.choice == choice);
        let key = wanted.map_or("", |each| each.key);
        if let Some(other) = self.other(&now.options, key) {
            let taken = "%s does something else already: see %s";
            return Err(t(taken, &[&t(key, &[]), &t(other.label, &[])]));
        }
        let mut options = now.options.clone();
        options.retain(|option| !self.ours(option));
        options.extend(wanted.map(|each| each.option.to_string()));
        keep(&now, options)
    }
}
