use std::sync::{Mutex, MutexGuard, PoisonError};

use solanum_common::status::Status;
use solanum_common::words::t;

use crate::list::{Action, Item, List, Look};
use crate::{clock, words};

pub const LIST: &str = "check.findings";
const PAGE: &str = "Check";
const VERDICT: &str = "verdict";
const SKIPPED: &str = "skipped";
pub const REST: &str = "rest";
const LINE: usize = 84;
const TITLE: usize = 60;
const SO: &str = ", so ";
const PARTS: [&str; 3] = [". ", SO, ": "];

static KEPT: Mutex<Vec<Item>> = Mutex::new(Vec::new());

fn kept() -> MutexGuard<'static, Vec<Item>> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn settle(list: &mut List) {
    if list.name == LIST {
        list.look = Look::Answer;
        list.section = PAGE.to_string();
    }
}

pub fn parted(text: &str) -> (String, String) {
    let whole = || (text.to_string(), String::new());
    if text.chars().count() <= TITLE {
        return whole();
    }
    let ends = PARTS
        .iter()
        .filter_map(|part| Some((text.find(part)?, *part)));
    let Some((end, part)) = ends.min() else {
        return whole();
    };
    let rest = &text[end + part.len()..];
    let rest = match part {
        SO => words::sentence(rest),
        _ => rest.to_string(),
    };
    (text[..end].to_string(), rest)
}

fn sentences(parts: &[&str]) -> String {
    let said = parts.iter().filter(|part| !part.is_empty());
    said.copied().collect::<Vec<_>>().join(". ")
}

fn wrong(item: Item) -> Item {
    let (title, rest) = parted(&item.label);
    let said = match item.said.as_slice() {
        [notes, fix] => [notes, fix].map(|words| words.replace('\n', ". ")),
        _ => [item.detail.clone(), String::new()],
    };
    let [notes, fix] = [&said[0], &said[1]].map(String::as_str);
    let told = match fix.is_empty() {
        true => sentences(&[&rest, notes]),
        false => sentences(&[&rest, fix]),
    };
    let told = match told.chars().count() <= LINE || fix.is_empty() {
        true => told,
        false => sentences(&[fix]),
    };
    let whole = sentences(&[&rest, notes, fix]);
    Item {
        whole: if whole == told { String::new() } else { whole },
        label: title,
        detail: told,
        helps: true,
        value: String::new(),
        ..item
    }
}

fn counted(items: &[Item], status: Status) -> usize {
    let same = items.iter().filter(|item| item.mark == Some(status));
    same.count()
}

fn answer(items: &[Item], skipped: &str) -> Item {
    let [failed, warned, passed] =
        [Status::Fail, Status::Warn, Status::Pass].map(|status| counted(items, status));
    let some = |words: &str, count: usize| (count > 0).then(|| t(words, &[&count]));
    let joined = |parts: [Option<String>; 2]| {
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        parts.join(", ")
    };
    let title = joined([some("%d failed", failed), some("%d to look at", warned)]);
    let title = match title.is_empty() {
        true => t("Nothing to look at", &[]),
        false => title,
    };
    let left = Some(skipped).filter(|words| !words.is_empty());
    let seen = joined([some("%d passed", passed), left.map(str::to_string)]);
    let when = t("Checked %s", &[&clock::lately(clock::now())]);
    let item = Item::new("answer", &title).detail(&sentences(&[&seen, &when]));
    item.answer()
}

pub fn seen(items: Vec<Item>) -> Vec<Item> {
    let left = |item: &Item| item.id == SKIPPED || item.mark == Some(Status::NotRun);
    let items = items.into_iter().filter(|item| item.id != VERDICT);
    let (mut skipped, items): (Vec<Item>, Vec<Item>) = items.partition(left);
    let words = match skipped.iter().find(|item| item.id == SKIPPED) {
        Some(item) => item.label.clone(),
        None if skipped.is_empty() => String::new(),
        None => t("%d not checked", &[&skipped.len()]),
    };
    let mut all = vec![answer(&items, &words)];
    let (rest, found): (Vec<Item>, Vec<Item>) = items
        .into_iter()
        .partition(|item| item.mark == Some(Status::Pass));
    for item in skipped.iter_mut().filter(|item| item.id == SKIPPED) {
        item.detail = item.said.join("\n").trim().to_string();
    }
    let mut rest: Vec<Item> = rest.into_iter().chain(skipped).collect();
    for item in &mut rest {
        item.value.clear();
        item.helps = true;
    }
    all.extend(found.into_iter().map(wrong));
    if !rest.is_empty() {
        let label = t("What passed, and what wasn't checked", &[]);
        let open = Action::inside(&t("Show", &[]));
        all.push(Item::new(REST, &label).does(open));
    }
    *kept() = rest;
    all
}

pub fn inside(id: &str) -> Option<Vec<Item>> {
    (id == REST).then(|| kept().clone())
}
