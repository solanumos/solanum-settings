use crate::entries;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub name: String,
}

pub fn all() -> Vec<App> {
    let mut found = entries::installed();
    found.retain(|entry| {
        let application = entry.value("Type") == "Application";
        application
            && !entry.is("NoDisplay")
            && !entry.is("Hidden")
            && !entry.id.contains([' ', '|'])
    });
    let mut apps: Vec<App> = found
        .iter()
        .map(|entry| App {
            id: entry.id.clone(),
            name: entry.name(),
        })
        .collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}
