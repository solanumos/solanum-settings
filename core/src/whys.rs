use std::collections::{HashMap, HashSet};

use solanum_common::words::t;

use crate::load::Part;
use crate::row::Row;

#[derive(Clone, Debug, Default)]
pub struct Whys(HashMap<String, String>);

impl Whys {
    pub fn told(&mut self, name: &str, why: Option<&String>) -> bool {
        let before = match why {
            Some(why) => self.0.insert(name.to_string(), why.clone()),
            None => self.0.remove(name),
        };
        before.as_ref() != why
    }

    pub fn once<'a>(&'a self, parts: &[Part<'a>]) -> Vec<(&'a str, &'a str)> {
        let mut said = HashSet::new();
        let mut once = |name: &str| {
            let why = self.0.get(name).map_or("", String::as_str);
            if said.insert(why) { why } else { "" }
        };
        let names = parts.iter().map(Part::name);
        names.map(|name| (name, once(name))).collect()
    }
}

impl Row {
    pub fn unread(&self, why: &str) -> String {
        let help = t(&self.help, &[]);
        match (why, help.as_str()) {
            ("", _) => String::new(),
            (why, "") => why.to_string(),
            (why, help) => format!("{help}\n{why}"),
        }
    }
}
