use serde::Deserialize;

use crate::own::Own;

pub const VALUE: &str = "{value}";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Toggle,
    Choice,
    Slider,
    Time,
    Text,
    Button,
    Note,
    Arrange,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Whose {
    #[default]
    Yours,
    Computer,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub value: String,
    #[serde(default)]
    pub label: String,
    pub link: Option<String>,
    pub to: Option<String>,
    pub put: Option<String>,
    #[serde(default)]
    pub live: Vec<String>,
    #[serde(default)]
    pub run: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tip {
    pub value: String,
    pub label: String,
    pub help: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Same {
    pub row: String,
    pub means: String,
    pub below: Option<f64>,
    #[serde(default)]
    pub when: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub name: String,
    pub page: String,
    #[serde(default)]
    pub section: String,
    #[serde(default)]
    pub after: String,
    pub label: String,
    pub help: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    pub kind: Kind,
    #[serde(default)]
    pub whose: Whose,
    #[serde(default, rename = "choice")]
    pub choices: Vec<Choice>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub lines: Vec<String>,
    #[serde(default)]
    pub press: String,
    pub default: Option<String>,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub device: String,
    #[serde(default)]
    pub when: Vec<String>,
    #[serde(default)]
    pub slow: bool,
    #[serde(default)]
    pub terminal: bool,
    #[serde(default)]
    pub live: Vec<String>,
    #[serde(default)]
    pub reload: Vec<String>,
    pub conf: Option<String>,
    pub key: Option<String>,
    pub line: Option<String>,
    pub file: Option<String>,
    pub gsettings: Option<String>,
    pub program: Option<String>,
    #[serde(default)]
    pub start: Vec<String>,
    pub dunst: Option<String>,
    pub rfkill: Option<String>,
    #[serde(default)]
    pub own: bool,
    #[serde(default)]
    pub get: Vec<String>,
    #[serde(default)]
    pub field: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub set: Vec<String>,
    pub root: Option<String>,
    #[serde(default)]
    pub run: Vec<String>,
    #[serde(default)]
    pub events: bool,
    pub tip: Option<Tip>,
    pub warn: Option<String>,
    #[serde(default)]
    pub same: Vec<Same>,
    #[serde(skip)]
    pub from: String,
}

#[derive(Clone, Copy)]
pub enum Keep<'a> {
    Links,
    Conf {
        package: &'a str,
        file: &'a str,
        key: &'a str,
    },
    Line {
        file: &'a str,
        line: &'a str,
    },
    Gsettings {
        schema: &'a str,
        key: &'a str,
    },
    Program {
        name: &'a str,
        start: &'a [String],
    },
    Dunst(&'a str),
    Rfkill,
    Command {
        get: &'a [String],
        field: &'a str,
    },
    Own(&'static Own),
    Root(&'a str),
    Run(&'a [String]),
    Nothing,
}

impl Row {
    pub fn valued(&self) -> bool {
        !matches!(self.kind, Kind::Button | Kind::Note)
    }
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Toggle => "toggle",
            Kind::Choice => "choice",
            Kind::Slider => "slider",
            Kind::Time => "time",
            Kind::Text => "text",
            Kind::Button => "button",
            Kind::Note => "note",
            Kind::Arrange => "arrange",
        }
    }
}

impl Whose {
    pub fn word(self) -> &'static str {
        match self {
            Whose::Yours => "yours",
            Whose::Computer => "computer",
        }
    }
}
