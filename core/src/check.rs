use crate::row::{Keep, Row};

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
}
