use crate::list::Look;
use crate::load::{Part, Settings};
use crate::pages;
use crate::row::Whose;

const BEFORE: [&str; 2] = ["the ", "your "];

#[derive(Clone, Debug)]
pub struct Group<'a> {
    pub text: &'a str,
    pub shared: bool,
    pub parts: Vec<Part<'a>>,
}

fn plain(text: &str) -> String {
    let text = text.to_lowercase();
    let bare = BEFORE.iter().find_map(|word| text.strip_prefix(word));
    bare.unwrap_or(&text).to_string()
}

fn same(one: &str, other: &str) -> bool {
    plain(one) == plain(other)
}

impl Part<'_> {
    pub fn heads(&self) -> bool {
        matches!(self, Part::List(list) if !matches!(list.look, Look::Row | Look::Facts))
    }

    fn label(&self) -> &str {
        match self {
            Part::Row(row) => &row.label,
            Part::List(list) => &list.label,
        }
    }

    fn whose(&self) -> Option<Whose> {
        match self {
            Part::Row(row) if row.valued() => Some(row.whose),
            _ => None,
        }
    }
}

impl<'a> Group<'a> {
    fn new(part: Part<'a>, begins: bool) -> Group<'a> {
        Group {
            text: if begins { part.section() } else { "" },
            shared: false,
            parts: vec![part],
        }
    }

    pub fn headed(&self) -> bool {
        self.parts.first().is_some_and(Part::heads)
    }

    fn settle(&mut self, page: &str, top: bool) {
        if self.text.is_empty() {
            return;
        }
        let first = self.parts.first();
        let named = same(self.text, page)
            || first.is_some_and(|first| same(self.text, first.label()))
            || matches!(first, Some(Part::List(list)) if list.look == Look::Facts);
        if self.headed() {
            self.text = if named { "" } else { self.text };
            return;
        }
        let whose: Vec<Whose> = self.parts.iter().filter_map(Part::whose).collect();
        let all = whose.iter().all(|whose| *whose == Whose::Computer);
        self.shared = all && whose.len() > usize::from(named);
        if named && top && !self.shared {
            self.text = "";
        }
    }
}

impl Settings {
    pub fn groups(&self, page: &str) -> Vec<Group<'_>> {
        let mut groups: Vec<Group> = Vec::new();
        let mut section = None;
        for part in self.parts(page).into_iter().filter(|part| !part.terminal()) {
            let begins = section != Some(part.section());
            section = Some(part.section());
            let last = groups.last_mut().filter(|group| !group.headed());
            match last.filter(|_| !begins && !part.heads()) {
                Some(group) => group.parts.push(part),
                None => groups.push(Group::new(part, begins)),
            }
        }
        let label = pages::find(page).map_or("", |page| page.label);
        for (at, group) in groups.iter_mut().enumerate() {
            group.settle(label, at == 0);
        }
        groups
    }
}
