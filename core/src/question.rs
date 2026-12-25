use serde::Deserialize;
use solanum_common::events::{Event, Kind};
use solanum_common::words::t;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Asks {
    Sure,
    Text,
    Password,
    File,
    Folder,
    #[serde(skip)]
    Files,
    #[serde(skip)]
    Keys,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub asks: Asks,
    pub text: String,
    pub items: Vec<String>,
    pub leave: String,
}

pub const FEW: usize = 6;
const LINES: usize = 12;
const LETTERS: usize = 1000;

pub fn leaves(word: &str) -> String {
    match word {
        "" => t("Go back", &[]),
        word => word.to_string(),
    }
}

impl Question {
    pub fn long(&self) -> bool {
        let text = &self.text;
        self.asks == Asks::Sure && (text.lines().count() > LINES || text.len() > LETTERS)
    }

    pub fn again(&self, typed: &str) -> Question {
        Question {
            items: vec![typed.to_string()],
            ..self.clone()
        }
    }

    pub fn split(&self) -> (&str, &str) {
        if let Some((title, rest)) = self.text.split_once('\n') {
            return (title, rest.trim_start_matches('\n'));
        }
        let end = self.text.find("? ").map_or(0, |at| at + 1);
        let (title, rest) = self.text.split_at(end);
        (title, rest.trim_start())
    }

    pub fn keys(&self) -> String {
        let mut items = self.items.iter().map(String::as_str);
        let (kept, why) = (items.next(), items.next());
        match (kept.unwrap_or_default(), why.unwrap_or_default()) {
            ("", "") => t("Press them now, or Esc to leave it", &[]),
            (kept, "") => t("Press them now, or Esc to keep %s", &[&kept]),
            (_, why) => why.to_string(),
        }
    }
}

impl Asks {
    pub fn question(self, text: &str, items: &[&str]) -> Question {
        Question {
            asks: self,
            text: text.to_string(),
            items: items.iter().map(|item| item.to_string()).collect(),
            leave: String::new(),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Asks::Sure => "choose",
            Asks::Text => "input",
            Asks::Password => "password",
            Asks::File => "file",
            Asks::Folder => "folder",
            Asks::Files => "files",
            Asks::Keys => "keys",
        }
    }

    pub fn typed(self) -> bool {
        !matches!(self, Asks::Sure | Asks::Password)
    }
}

impl From<Event> for Question {
    fn from(event: Event) -> Question {
        Question {
            asks: match event.kind {
                Kind::Choose => Asks::Sure,
                Kind::Password => Asks::Password,
                _ => Asks::Text,
            },
            text: event.text,
            items: event.items,
            leave: event.leave,
        }
    }
}
