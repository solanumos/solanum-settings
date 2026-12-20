use std::process::ExitCode;

use serde_json::{Value, json};
use settings_core::Settings;
use settings_core::list::{Action, Item, List, MARKS};
use settings_core::question::Asks;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::{FAILED, REFUSED, said, show, talk};

fn chosen<'a>(all: &'a Settings, page: Option<&str>) -> Result<Vec<&'a List>, ExitCode> {
    show::known(page)?;
    let on = |list: &&List| page.is_none_or(|page| list.page == page);
    Ok(all.lists.iter().filter(on).collect())
}

fn action(action: &Action) -> Value {
    let asks = action.asks.as_ref();
    json!({
        "name": action.name,
        "label": action.label,
        "asks": asks.map(|question| question.asks.word()),
        "question": asks.map(|question| &question.text),
        "goes": action.goes.as_ref().map(|(page, row)| json!([page, row])),
        "events": action.steps,
    })
}

fn mark(status: Status) -> &'static str {
    let found = MARKS.iter().find(|(_, each)| *each == status);
    found.map_or("", |(word, _)| *word)
}

fn item(item: &Item) -> Value {
    let levels = item.graph.iter().map(|bar| bar.map(|bar| bar.level));
    json!({
        "id": item.id,
        "label": item.label,
        "detail": item.detail,
        "value": item.value,
        "mark": item.mark.map(mark),
        "graph": levels.collect::<Vec<_>>(),
        "picture": item.picture,
        "actions": item.actions.iter().map(action).collect::<Vec<_>>(),
    })
}

fn one(list: &List) -> Value {
    let read = settings_core::items(list);
    json!({
        "name": list.name,
        "page": list.page,
        "section": list.section,
        "label": list.label,
        "help": list.help,
        "keywords": list.keywords,
        "from": list.from,
        "actions": list.whole().iter().map(action).collect::<Vec<_>>(),
        "items": read.as_ref().ok().map(|items| items.iter().map(item).collect::<Vec<_>>()),
        "why": read.as_ref().err(),
    })
}

pub fn json(all: &Settings, page: Option<&str>) -> Result<ExitCode, ExitCode> {
    let lists: Vec<Value> = chosen(all, page)?.into_iter().map(one).collect();
    println!("{}", json!({"lists": lists}));
    Ok(ExitCode::SUCCESS)
}

pub fn plain(all: &Settings, page: Option<&str>) -> Result<ExitCode, ExitCode> {
    for list in chosen(all, page)? {
        println!("{}  {}", list.name, list.label);
        match settings_core::items(list) {
            Err(why) => println!("  {why}"),
            Ok(items) => {
                for item in items {
                    println!("  {}  {}  {}", item.id, item.label, item.value);
                }
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn found(list: &List, id: &str, name: &str) -> Result<Action, ExitCode> {
    let actions = if id.is_empty() {
        list.whole()
    } else {
        let items = settings_core::items(list).map_err(|why| said(FAILED, &why))?;
        let item = items.into_iter().find(|item| item.id == id);
        let gone = || said(REFUSED, &t("%s has no %s", &[&list.name, &id]));
        item.ok_or_else(gone)?.actions
    };
    let action = actions.into_iter().find(|action| action.name == name);
    action.ok_or_else(|| said(REFUSED, &t("%s can't %s here", &[&list.name, &name])))
}

pub fn act(
    all: &Settings,
    name: &str,
    id: &str,
    action: &str,
    text: Option<&str>,
) -> Result<ExitCode, ExitCode> {
    let list = all.lists.iter().find(|list| list.name == name);
    let list = list.ok_or_else(|| said(REFUSED, &t("There's no list %s here", &[&name])))?;
    let found = found(list, id, action)?;
    let asks = found.asks.filter(|question| question.asks != Asks::Sure);
    let text = match (text, asks) {
        (Some(text), _) => text.to_string(),
        (None, None) => String::new(),
        (None, Some(question)) => {
            let given = talk::ask(&question);
            given.ok_or_else(|| said(REFUSED, &t("%s needs an answer", &[&action])))?
        }
    };
    if let Some((page, row)) = found.goes {
        return crate::open(all, &page, Some(&row));
    }
    let done = talk::with(|talk| settings_core::act(list, id, action, &text, talk));
    Ok(match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => said(FAILED, &why),
    })
}
