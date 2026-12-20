use solanum_common::words::t;

use crate::job::{self, Call, Talk};
use crate::list::{Item, List};
use crate::question::Asks;
use crate::{json, own};

pub fn items(list: &List) -> Result<Vec<Item>, String> {
    match own::list(&list.name).filter(|_| list.own) {
        Some(live) => (live.read)(),
        None => json::items(list),
    }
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
