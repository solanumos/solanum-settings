use crate::job::Call;
use crate::list::Item;

pub struct Live {
    pub name: &'static str,
    pub here: fn() -> bool,
    pub read: fn() -> Result<Vec<Item>, String>,
    pub act: fn(&Call) -> Result<(), String>,
}

const LISTS: [&[Live]; 0] = [];

pub fn list(name: &str) -> Option<&'static Live> {
    LISTS.into_iter().flatten().find(|live| live.name == name)
}
