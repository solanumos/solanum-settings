use crate::row::Kind;

pub type Hint = (&'static str, &'static str);

pub const KEYS: Hint = ("?", "keys");
pub const PAGES: [Hint; 3] = [("Up Down", "pages"), ("Enter", "open"), KEYS];
pub const RUN: [Hint; 3] = [("Up Down", "move"), ("Enter", "stop or close"), KEYS];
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
    ("Space", "Flip a switch, or see what else a row can do"),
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

const MOVE: Hint = ("Up Down", "move");

pub fn hints(kind: Kind) -> &'static [Hint] {
    match kind {
        Kind::Toggle => &[MOVE, ("Space", "flip"), KEYS],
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
