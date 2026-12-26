use std::process::ExitCode;

use serde_json::{Value, json};
use settings_core::Settings;
use settings_core::list::{Action, Control, Item, List, MARKS, SET};
use settings_core::question::Asks;
use settings_core::whys;
use solanum_common::events::clean;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::{FAILED, REFUSED, said, show, talk};

type Found = (Action, Option<Control>);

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
        "inside": action.inside,
    })
}

fn control(control: &Control) -> Value {
    let choice = |(value, label): &(String, String)| json!({"value": value, "label": label});
    json!({
        "kind": control.kind.word(),
        "choices": control.choices.iter().map(choice).collect::<Vec<_>>(),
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
        "share": item.share,
        "picture": item.picture,
        "keywords": item.keywords,
        "control": item.control.as_ref().map(control),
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

fn line(item: &Item) -> String {
    clean(&format!("{}  {}  {}", item.id, item.label, item.value)).into_owned()
}

fn told(why: &str) -> String {
    let warn = Status::Warn;
    match whys::plain(why) {
        true => clean(why).into_owned(),
        false => format!("{} {}  {}", warn.square(), warn.word(), clean(why)),
    }
}

pub fn plain(all: &Settings, page: Option<&str>) -> Result<ExitCode, ExitCode> {
    for list in chosen(all, page)? {
        println!("{}  {}", list.name, list.label);
        match settings_core::items(list) {
            Err(why) => println!("  {}", told(&why)),
            Ok(items) => {
                for item in items {
                    println!("  {}", line(&item));
                }
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn find<'a>(all: &'a Settings, name: &str) -> Result<&'a List, ExitCode> {
    let list = all.lists.iter().find(|list| list.name == name);
    list.ok_or_else(|| said(REFUSED, &t("There's no list %s here", &[&name])))
}

fn within(list: &List, id: &str) -> Result<Vec<Item>, ExitCode> {
    settings_core::inside(list, id).map_err(|why| said(FAILED, &why))
}

pub fn inside(all: &Settings, name: &str, id: &str, asked: bool) -> Result<ExitCode, ExitCode> {
    let items = within(find(all, name)?, id)?;
    if asked {
        let items: Vec<Value> = items.iter().map(item).collect();
        println!("{}", json!({"items": items}));
        return Ok(ExitCode::SUCCESS);
    }
    for item in items {
        println!("{}", line(&item));
    }
    Ok(ExitCode::SUCCESS)
}

fn offered(item: Item, own: &str, name: &str) -> Option<Found> {
    if let Some(control) = item.control.filter(|_| own == name) {
        let change = Action::new(name, &item.label).text(&item.label, &item.value);
        return Some((change, Some(control)));
    }
    let mut actions = item.actions.into_iter();
    let action = actions.find(|action| action.name == name)?;
    Some((action, None))
}

fn found(list: &List, id: &str, name: &str) -> Result<Found, ExitCode> {
    let refused = || said(REFUSED, &t("%s can't %s here", &[&list.name, &name]));
    if id.is_empty() {
        let mut whole = list.whole().into_iter();
        let action = whole.find(|action| action.name == name);
        return Ok((action.ok_or_else(refused)?, None));
    }
    let items = settings_core::items(list).map_err(|why| said(FAILED, &why))?;
    let item = items.into_iter().find(|item| item.id == id);
    let gone = || said(REFUSED, &t("%s has no %s", &[&list.name, &id]));
    let item = item.ok_or_else(gone)?;
    let opens = item.actions.iter().any(|action| action.inside);
    if let Some(found) = offered(item, SET, name) {
        return Ok(found);
    }
    let inside = if opens { within(list, id)? } else { Vec::new() };
    let mut inside = inside.into_iter().map(|item| (item.id.clone(), item));
    let found = inside.find_map(|(own, item)| offered(item, &own, name));
    found.ok_or_else(refused)
}

pub fn act(
    all: &Settings,
    name: &str,
    id: &str,
    action: &str,
    text: Option<&str>,
) -> Result<ExitCode, ExitCode> {
    let list = find(all, name)?;
    let (found, control) = found(list, id, action)?;
    if found.inside {
        return inside(all, name, id, false);
    }
    let asks = found.asks.filter(|question| question.asks != Asks::Sure);
    let text = match (text, asks) {
        (Some(text), _) => text.to_string(),
        (None, None) => String::new(),
        (None, Some(question)) => {
            let given = talk::ask(&question);
            given.ok_or_else(|| said(REFUSED, &t("%s needs an answer", &[&action])))?
        }
    };
    if control.is_some_and(|control| !control.allows(&text)) {
        return Err(said(REFUSED, &t("%s doesn't take %s", &[&action, &text])));
    }
    if let Some((page, row)) = found.goes {
        return crate::open(all, &page, Some(&row));
    }
    let done = talk::with(|talk| settings_core::act(list, id, action, &text, talk));
    Ok(match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => said(FAILED, &why),
    })
}
