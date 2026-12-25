use solanum_common::words::t;

use crate::list::{Action, Item, REMOVE};
use crate::row::{Kind, Row};

pub type Hint = (&'static str, &'static str);
pub type Said = (&'static str, String);

pub const KEYS: Hint = ("?", "keys");
pub const PAGES: [Hint; 3] = [("Up Down", "pages"), ("Enter", "open"), KEYS];
pub const ARRANGE: [Hint; 3] = [MOVE, ("Enter", "arrange"), KEYS];
pub const TILE: [Hint; 5] = [
    ("Left Right", "move"),
    ("Enter", "open"),
    ("Delete", "remove"),
    ("Space", "more"),
    KEYS,
];
pub const SHEET: [Hint; 10] = [
    ("Up Down", "Go to the row above or below"),
    (
        "Left Right",
        "Change a choice or a slider, or go to the next tile",
    ),
    (
        "Enter",
        "Open, choose, edit, or do what the row's button says",
    ),
    (
        "Space",
        "Turn a switch on or off, or see what else a row can do",
    ),
    ("Tab", "Go between the pages and the rows"),
    ("/", "Search every setting; typing does too"),
    ("Esc", "Go back: stop editing, clear the search, close"),
    ("Shift Arrows", "Move a widget in a list you put in order"),
    (
        "Delete",
        "Take a widget off that list, or a picture to the Trash",
    ),
    ("?", "Show this sheet"),
];
const TERMINAL: [Hint; 5] = [
    ("Left Right", "Change a choice or a slider"),
    ("Delete", "Take a widget off that list"),
    ("Page Up Down", "Go ten rows up or down"),
    ("Left", "Go to the pages, from a row that doesn't change"),
    ("Ctrl+C", "Close Settings"),
];

const MOVE: Hint = ("Up Down", "move");

pub fn in_terminal() -> Vec<Hint> {
    let own = |keys: &str| TERMINAL.iter().find(|hint| hint.0 == keys);
    let shared = SHEET.iter().map(|hint| own(hint.0).unwrap_or(hint));
    let more = TERMINAL
        .iter()
        .filter(|(keys, _)| !SHEET.iter().any(|hint| hint.0 == *keys));
    shared.chain(more).copied().collect()
}

pub fn hints(kind: Kind) -> &'static [Hint] {
    match kind {
        Kind::Toggle => &[MOVE, ("Space", "on or off"), KEYS],
        Kind::Choice => &[MOVE, ("Left Right", "change"), ("Enter", "choose"), KEYS],
        Kind::Slider => &[MOVE, ("Left Right", "change"), KEYS],
        Kind::Time | Kind::Text => &[MOVE, ("Enter", "edit"), KEYS],
        Kind::Button => &[MOVE, ("Enter", "open"), KEYS],
        Kind::Note => &[MOVE, KEYS],
        Kind::Arrange => &[
            ("Left Right", "choose"),
            ("Shift Arrows", "move"),
            ("Delete", "remove"),
            KEYS,
        ],
    }
}

pub fn run(running: bool) -> Vec<Said> {
    let enter = if running { "stop" } else { "close" };
    said(&[MOVE, ("Enter", enter), KEYS])
}

pub fn said(hints: &[Hint]) -> Vec<Said> {
    let word = |(keys, word): &Hint| (*keys, t(word, &[]));
    hints.iter().map(word).collect()
}

pub fn actions(actions: &[Action], more: bool) -> Vec<Said> {
    let mut hints = said(&[MOVE]);
    if let Some(first) = actions.first() {
        hints.push(("Enter", first.label.to_lowercase()));
    }
    if more || actions.len() > 1 {
        hints.push(("Space", t("more", &[])));
    }
    hints.extend(said(&[KEYS]));
    hints
}

pub fn row(row: &Row) -> Vec<Said> {
    match row.press.is_empty() {
        true => said(hints(row.kind)),
        false => actions(&[Action::new("press", &t(&row.press, &[]))], false),
    }
}

pub fn item(item: &Item) -> Vec<Said> {
    match &item.control {
        Some(control) => said(hints(control.kind)),
        None => actions(&item.actions, item.has_more()),
    }
}

pub fn tile(item: &Item) -> Vec<Said> {
    let [go, open, remove, more, keys] = TILE.map(|(keys, word)| (keys, t(word, &[])));
    let first = item.actions.first().filter(|_| !item.now);
    let first = first.map(|action| match item.id.is_empty() {
        true => (open.0, item.label.to_lowercase()),
        false => (open.0, action.label.to_lowercase()),
    });
    let removes = item.others().any(|action| action.name == REMOVE);
    let others = item.others().any(|action| action.name != REMOVE);
    let own = first.into_iter().chain(removes.then_some(remove));
    let own = own.chain(others.then_some(more));
    std::iter::once(go).chain(own).chain([keys]).collect()
}
