use std::collections::{HashMap, HashSet};

use solanum_common::words::t;

use crate::load::Part;

const OFF: [&str; 5] = [
    "Bluetooth is off",
    "No phone is paired here",
    "This computer has no Bluetooth adapter",
    "Wi-Fi is off",
    "Wi-Fi is off with the computer's own switch",
];

#[derive(Clone, Debug, Default)]
pub struct Whys(HashMap<String, String>);

pub fn plain(why: &str) -> bool {
    !why.is_empty() && OFF.iter().any(|words| t(words, &[]) == why)
}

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
