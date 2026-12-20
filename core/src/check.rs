use crate::pages;
use crate::row::{Keep, Kind, Row};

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
            _ if !self.get.is_empty() => Keep::Command {
                get: &self.get,
                set: &self.set,
            },
            _ if !self.run.is_empty() => Keep::Run(&self.run),
            _ if self.choices.iter().any(|choice| choice.link.is_some()) => Keep::Links,
            _ => Keep::Nothing,
        }
    }

    fn ways(&self) -> usize {
        [
            self.conf.is_some() || self.key.is_some(),
            self.line.is_some()
                || self.file.is_some()
                || self.choices.iter().any(|choice| choice.put.is_some()),
            self.gsettings.is_some(),
            self.program.is_some() || !self.start.is_empty(),
            self.dunst.is_some(),
            self.rfkill.is_some(),
            !self.get.is_empty() || !self.set.is_empty(),
            self.root.is_some(),
            !self.run.is_empty(),
            self.choices
                .iter()
                .any(|choice| choice.link.is_some() || choice.to.is_some()),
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
        let wanted = usize::from(self.kind != Kind::Note);
        if self.ways() != wanted || (wanted == 1) == (keep == Keep::Nothing) {
            return Err("a row keeps its value one whole way, and a note none".to_string());
        }
        let kind = self.kind;
        let valued = !matches!(kind, Kind::Button | Kind::Note);
        let fixed = matches!(kind, Kind::Toggle | Kind::Choice | Kind::Slider);
        let fits = match keep {
            Keep::Links => matches!(kind, Kind::Toggle | Kind::Choice),
            Keep::Program { .. } | Keep::Dunst(_) | Keep::Rfkill => kind == Kind::Toggle,
            Keep::Line { .. } => fixed,
            Keep::Run(_) => kind == Kind::Button,
            Keep::Nothing => kind == Kind::Note,
            Keep::Command { set, .. } => valued && !set.is_empty(),
            Keep::Conf { .. } | Keep::Gsettings { .. } | Keep::Root(_) => valued,
        };
        if !fits {
            return Err(format!("a {} can't keep its value this way", kind.word()));
        }
        self.parts(keep)?;
        self.choices_fit()?;
        self.slider_fits()?;
        let mut lines = self
            .live
            .iter()
            .chain(self.choices.iter().flat_map(|choice| &choice.live));
        if lines.any(|line| line.contains("%s")) && !fixed && !matches!(keep, Keep::Root(_)) {
            return Err("only fixed values can go into a live line".to_string());
        }
        if !self.reload.iter().all(|name| named(name)) {
            return Err("a reload names a file in reload.d".to_string());
        }
        Ok(())
    }

    fn parts(&self, keep: Keep) -> Result<(), String> {
        let fine = match keep {
            Keep::Conf { package, file, key } => named(package) && inside(file) && one_line(key),
            Keep::Line { file, line } => lines_fit(self, file, line),
            Keep::Program { name, start } => {
                one_line(name) && !name.contains('/') && !start.is_empty()
            }
            Keep::Root(verb) => crate::root::VERBS.contains(&verb),
            Keep::Links => {
                let paths = |choice: &&crate::row::Choice| match (&choice.link, &choice.to) {
                    (Some(link), Some(to)) => inside(link) && to.starts_with('/'),
                    (None, None) => true,
                    _ => false,
                };
                let plain = self.choices.iter().filter(|choice| choice.link.is_none());
                self.choices.iter().all(|choice| paths(&choice)) && plain.count() == 1
            }
            _ => true,
        };
        if fine {
            Ok(())
        } else {
            Err("its way of keeping a value is missing a part".to_string())
        }
    }
}
