use crate::list::Look;
use crate::load::{Part, Settings};

#[derive(Clone, Debug)]
pub struct Group<'a> {
    pub text: &'a str,
    pub parts: Vec<Part<'a>>,
}

impl Part<'_> {
    pub fn heads(&self) -> bool {
        matches!(self, Part::List(list) if !matches!(list.look, Look::Row | Look::Facts))
    }
}

impl<'a> Group<'a> {
    fn new(part: Part<'a>, begins: bool) -> Group<'a> {
        Group {
            text: if begins { part.section() } else { "" },
            parts: vec![part],
        }
    }

    pub fn headed(&self) -> bool {
        self.parts.first().is_some_and(Part::heads)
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
        groups
    }
}
