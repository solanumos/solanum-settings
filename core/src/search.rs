use solanum_common::words::t;

use crate::list::{Item, List};
use crate::load::Part;

pub const MANY: usize = 12;

impl Part<'_> {
    pub fn words(&self) -> Vec<String> {
        let (label, keywords) = match self {
            Part::Row(row) => (&row.label, &row.keywords),
            Part::List(list) => (&list.label, &list.keywords),
        };
        let label = std::iter::once(t(label, &[]));
        label.chain(keywords.iter().cloned()).collect()
    }
}

impl List {
    pub fn words(&self, item: &Item) -> Vec<String> {
        let mut words = self.keywords.clone();
        words.push(t(&self.label, &[]));
        words.push(item.keywords.clone());
        words
    }
}

pub fn words(parts: &[Part]) -> Vec<String> {
    let shown = parts.iter().filter(|part| !part.terminal());
    shown.flat_map(Part::words).collect()
}

pub fn finds(typed: &str, page: &str, words: &[String]) -> bool {
    let all = format!("{page} {}", words.join(" ")).to_lowercase();
    let mut typed = typed.split_whitespace();
    typed.all(|word| all.contains(&word.to_lowercase()))
}
