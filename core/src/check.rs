use solanum_common::words::t;

use crate::devices::KINDS;
use crate::row::{Choice, Keep, Kind, Row, Same, Tip};
use crate::{own, pages};

pub fn named(text: &str) -> bool {
    text.len() <= 64
        && text.split(['.', '-']).all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

pub fn one_line(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(['\n', '\r', '\0'])
}

pub fn inside(path: &str) -> bool {
    !path.starts_with('/')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn lines_fit(row: &Row, file: &str, line: &str) -> bool {
    let puts = row.choices.iter().filter(|choice| choice.put.is_some());
    let puts = puts.count();
    inside(file)
        && line.lines().all(|each| each.matches("%s").count() == 1)
        && (puts == 0 || puts == row.choices.len())
}

fn links_fit(row: &Row) -> bool {
    let paths = |choice: &Choice| match (&choice.link, &choice.to) {
        (Some(link), Some(to)) => inside(link) && to.starts_with('/'),
        (None, None) => true,
        _ => false,
    };
    let plain = row.choices.iter().filter(|choice| choice.link.is_none());
    row.choices.iter().all(paths) && plain.count() == 1
}

pub fn condition(text: &str) -> Option<(&str, bool, &str)> {
    let (name, value) = text.split_once('=')?;
    match name.strip_suffix('!') {
        Some(name) => Some((name, false, value)),
        None => Some((name, true, value)),
    }
}

pub fn conditions(when: &[String]) -> bool {
    let named = |text: &String| condition(text).is_some_and(|each| named(each.0));
    when.iter().all(named)
}

pub fn fitting(when: &[String], value: impl Fn(&str) -> Option<String>) -> bool {
    let holds = |text: &String| {
        condition(text).is_some_and(|(name, same, wanted)| {
            value(name).is_some_and(|value| (value == wanted) == same)
        })
    };
    when.is_empty() || when.iter().any(holds)
}

impl Same {
    fn clash(&self, own: &str, other: &str) -> Option<String> {
        let Some(below) = self.below else {
            return (own == other).then(|| t(&self.means, &[]));
        };
        let [own, other] = [own, other].map(|value| value.parse().unwrap_or(0.0));
        let most = if other > 0.0 { other } else { below };
        (own >= most).then(|| t(&self.means, &[&most]))
    }
}

impl Row {
    pub fn keep(&self) -> Keep<'_> {
        let conf = self.conf.as_deref().and_then(|conf| conf.split_once('/'));
        if let (Some((package, file)), Some(key)) = (conf, &self.key) {
            return Keep::Conf { package, file, key };
        }
        if let (Some(line), Some(file)) = (&self.line, &self.file) {
            return Keep::Line { file, line };
        }
        let gsettings = self
            .gsettings
            .as_deref()
            .and_then(|text| text.split_once(' '));
        if let Some((schema, key)) = gsettings {
            return Keep::Gsettings { schema, key };
        }
        match self {
            Row {
                program: Some(name),
                ..
            } => Keep::Program {
                name,
                start: &self.start,
            },
            Row {
                dunst: Some(rule), ..
            } => Keep::Dunst(rule),
            Row {
                rfkill: Some(_), ..
            } => Keep::Rfkill,
            Row {
                root: Some(verb), ..
            } => Keep::Root(verb),
            Row { own: true, .. } => own::row(&self.name).map_or(Keep::Nothing, Keep::Own),
            _ if !self.get.is_empty() => Keep::Command {
                get: &self.get,
                field: &self.field,
            },
            _ if !self.run.is_empty() => Keep::Run(&self.run),
            _ if self.choices.iter().any(|choice| choice.link.is_some()) => Keep::Links,
            _ => Keep::Nothing,
        }
    }

    fn ways(&self) -> usize {
        let any = |has: fn(&Choice) -> bool| self.choices.iter().any(has);
        [
            self.conf.is_some() || self.key.is_some(),
            self.line.is_some() || self.file.is_some() || any(|choice| choice.put.is_some()),
            self.gsettings.is_some(),
            self.program.is_some() || !self.start.is_empty(),
            self.dunst.is_some(),
            self.rfkill.is_some(),
            self.own,
            !self.get.is_empty() || !self.set.is_empty() || any(|choice| !choice.run.is_empty()),
            self.root.is_some(),
            !self.run.is_empty(),
            any(|choice| choice.link.is_some() || choice.to.is_some()),
        ]
        .into_iter()
        .filter(|way| *way)
        .count()
    }

    pub fn check(&self) -> Result<(), String> {
        if !named(&self.name) {
            return Err(format!(
                "{} isn't a row's name: lowercase words joined by dots or dashes",
                self.name
            ));
        }
        self.fits().map_err(|why| format!("{}: {why}", self.name))
    }

    fn fits(&self) -> Result<(), String> {
        if pages::find(&self.page).is_none() {
            return Err(format!("there's no page {}", self.page));
        }
        if !one_line(&self.label) || !one_line(&self.help) {
            return Err("its label and help must each be one line".to_string());
        }
        let keep = self.keep();
        let kind = self.kind;
        let wanted = usize::from(kind != Kind::Note);
        if self.ways() != wanted || (wanted == 1) == matches!(keep, Keep::Nothing) {
            return Err("a row keeps its value one whole way, and a note none".to_string());
        }
        if !self.holds(keep) {
            return Err(format!("a {} can't keep its value this way", kind.word()));
        }
        self.parts(keep)?;
        self.choices_fit()?;
        self.slider_fits()?;
        self.extras()?;
        let fixed = matches!(kind, Kind::Toggle | Kind::Choice | Kind::Slider);
        let mut lines = self
            .live
            .iter()
            .chain(self.choices.iter().flat_map(|choice| &choice.live));
        if lines.any(|line| line.contains("%s")) && !fixed && !matches!(keep, Keep::Root(_)) {
            return Err("only fixed values can go into a live line".to_string());
        }
        Ok(())
    }

    fn holds(&self, keep: Keep) -> bool {
        let kind = self.kind;
        let valued = !matches!(kind, Kind::Button | Kind::Note);
        let fixed = matches!(kind, Kind::Toggle | Kind::Choice | Kind::Slider);
        match keep {
            Keep::Links => matches!(kind, Kind::Toggle | Kind::Choice),
            Keep::Program { .. } | Keep::Dunst(_) | Keep::Rfkill => kind == Kind::Toggle,
            Keep::Line { .. } => fixed,
            Keep::Run(_) => kind == Kind::Button,
            Keep::Nothing => kind == Kind::Note,
            Keep::Own(_) => kind != Kind::Note,
            Keep::Command { .. } => {
                let runs = self.choices.iter().all(|choice| !choice.run.is_empty());
                valued && self.set.is_empty() == (runs && !self.choices.is_empty())
            }
            Keep::Conf { .. } | Keep::Gsettings { .. } | Keep::Root(_) => valued,
        }
    }

    fn parts(&self, keep: Keep) -> Result<(), String> {
        let fine = match keep {
            Keep::Conf { package, file, key } => named(package) && inside(file) && one_line(key),
            Keep::Line { file, line } => lines_fit(self, file, line),
            Keep::Program { name, start } => {
                one_line(name) && !name.contains('/') && !start.is_empty()
            }
            Keep::Root(verb) => crate::root::VERBS.contains(&verb),
            Keep::Links => links_fit(self),
            _ => true,
        };
        if fine {
            Ok(())
        } else {
            Err("its way of keeping a value is missing a part".to_string())
        }
    }

    fn extras(&self) -> Result<(), String> {
        if !self.reload.iter().all(|name| named(name)) {
            return Err("a reload names a file in reload.d".to_string());
        }
        let runs = matches!(self.keep(), Keep::Run(_) | Keep::Command { .. });
        if self.events && !runs {
            return Err("only a command speaks events".to_string());
        }
        if !self.why.is_empty() && (self.kind != Kind::Toggle || self.field.is_empty()) {
            return Err("why goes with a toggle's field".to_string());
        }
        if !conditions(&self.when) {
            return Err("when holds conditions such as other.row=yes".to_string());
        }
        if !self.lines.is_empty() && self.kind != Kind::Arrange {
            return Err("only an arrange row has lines".to_string());
        }
        let said = |tip: &Tip| one_line(&tip.label) && one_line(&tip.help);
        if self.tip.as_ref().is_some_and(|tip| !said(tip)) {
            return Err("a tip has a label and help, one line each".to_string());
        }
        let told =
            |same: &Same| named(&same.row) && one_line(&same.means) && conditions(&same.when);
        if !self.same.iter().all(told) {
            return Err("same names another row, and what it means in one line".to_string());
        }
        if self.terminal && !self.valued() {
            return Err("a row for the terminal alone has a value".to_string());
        }
        if !self.device.is_empty() && !KINDS.contains(&self.device.as_str()) {
            return Err("a device is one of Sway's kinds of input".to_string());
        }
        if !self.press.is_empty() && self.kind != Kind::Button {
            return Err("only a button has a word to press".to_string());
        }
        Ok(())
    }

    pub fn clashes(&self, value: impl Fn(&str) -> Option<String>) -> Option<String> {
        let own = value(&self.name)?;
        let mut others = self.same.iter().filter(|same| fitting(&same.when, &value));
        others.find_map(|same| same.clash(&own, &value(&same.row)?))
    }

    pub fn fitting(&self, value: impl Fn(&str) -> Option<String>) -> bool {
        fitting(&self.when, value)
    }
}
