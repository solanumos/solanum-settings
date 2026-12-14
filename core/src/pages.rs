const TABLE: &str = include_str!("../pages.tsv");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub help: &'static str,
}

pub fn all() -> impl Iterator<Item = Page> {
    TABLE.lines().filter_map(|line| {
        let mut fields = line.split('\t');
        Some(Page {
            id: fields.next()?,
            label: fields.next()?,
            group: fields.next()?,
            help: fields.next()?,
        })
    })
}

pub fn find(id: &str) -> Option<Page> {
    all().find(|page| page.id == id)
}

pub fn order(id: &str) -> usize {
    all().position(|page| page.id == id).unwrap_or(usize::MAX)
}
