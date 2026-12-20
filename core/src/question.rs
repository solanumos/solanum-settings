use serde::Deserialize;
use solanum_common::events::{Event, Kind};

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
}

impl Asks {
    pub fn question(self, text: &str, items: &[&str]) -> Question {
        Question {
            asks: self,
            text: text.to_string(),
            items: items.iter().map(|item| item.to_string()).collect(),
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
        }
    }
}
