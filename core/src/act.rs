use solanum_common::words::t;

use crate::job::{self, Call, Talk};
use crate::list::{Item, List};
use crate::pages::check;
use crate::question::Asks;
use crate::{json, own};

pub fn items(list: &List) -> Result<Vec<Item>, String> {
    match own::list(&list.name).filter(|_| list.own) {
        Some(live) => (live.read)(),
        None => json::items(list),
    }
}

fn quiet(item: Item) -> Item {
    match item.short {
        Some(short) => Item {
            whole: item.detail,
            detail: short,
            short: None,
            ..item
        },
        None => item,
    }
}

pub fn seen(list: &List) -> Result<Vec<Item>, String> {
    let items = items(list)?;
    Ok(match list.name.as_str() {
        check::LIST => check::seen(items),
        _ => items.into_iter().map(quiet).collect(),
    })
}

pub fn inside(list: &List, item: &str) -> Result<Vec<Item>, String> {
    if let Some(items) = check::inside(item).filter(|_| list.name == check::LIST) {
        return Ok(items);
    }
    let live = own::list(&list.name).filter(|_| list.own);
    let read = live.and_then(|live| live.inside);
    let nothing = || t("%s has no settings of its own there", &[&list.name]);
    read.ok_or_else(nothing)?(item)
}

pub fn act(list: &List, item: &str, action: &str, text: &str, talk: &Talk) -> Result<(), String> {
    if let Some(live) = own::list(&list.name).filter(|_| list.own) {
        return (live.act)(&Call {
            item,
            action,
            text,
            talk,
        });
    }
    let does = list
        .does(action, item.is_empty())
        .ok_or_else(|| t("%s can't %s", &[&list.name, &action]))?;
    let command = job::words(&does.run, item, text)?;
    if does.events {
        return job::steps(&command, talk);
    }
    let secret = (does.asks == Some(Asks::Password)).then_some(text);
    job::plain(&command, secret)
}
