use solanum_common::words::t;

use crate::entries::{self, Entry};
use crate::{language, region};

const MARK: &str = "X-Solanum-Language";

pub fn chosen() -> Vec<(Entry, String)> {
    let own = entries::marked(MARK).into_iter();
    own.map(|entry| {
        let name = entry.value(MARK).to_string();
        (entry, name)
    })
    .collect()
}

pub fn others() -> Vec<Entry> {
    entries::untouched()
}

pub fn words(name: &str) -> String {
    let base = name.split(['.', '@']).next().unwrap_or(name);
    let short = base.split('_').next().unwrap_or(base);
    format!("LANGUAGE={base}:{short} LANG={name}")
}

pub fn add(id: &str, name: &str) -> Result<(), String> {
    language::allows(name)?;
    let app = others().into_iter().find(|app| app.id == id);
    let app = app.ok_or_else(|| t("There's no app %s here to add", &[&id]))?;
    region::made(name)?;
    entries::keep_own(id, &app.run_with(&words(name), &[(MARK, name)]))
}

pub fn remove(id: &str) -> Result<(), String> {
    entries::drop_own(id, MARK)
}
