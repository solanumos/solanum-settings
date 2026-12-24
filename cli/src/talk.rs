use std::io::{self, BufRead, IsTerminal};

use settings_core::job::{self, Talk};
use settings_core::question::{Asks, Question};
use solanum_common::events::{Event, Kind, clean};
use solanum_common::words::t;

use crate::code;

fn lines(text: &str) -> String {
    let lines: Vec<_> = text.lines().map(clean).collect();
    lines.join("\n")
}

fn say(event: Event) {
    if job::reason(&event).is_some() {
        return;
    }
    match event.kind {
        Kind::Warn => eprintln!("{}", lines(&event.text)),
        Kind::Progress | Kind::Log => {}
        _ => println!("{}", lines(&event.text)),
    }
}

fn keys(question: &Question) -> String {
    let why = question.items.get(1).filter(|why| !why.is_empty());
    let typed = || t("Type them, such as Super+Shift+G", &[]);
    why.cloned().unwrap_or_else(typed)
}

pub fn ask(question: &Question) -> Option<String> {
    let secret = question.asks == Asks::Password;
    if secret && io::stdin().is_terminal() {
        let words = t("Give the password on standard input, not here", &[]);
        eprintln!("solanum-settings: {words}");
        return None;
    }
    eprintln!("{}", question.text);
    match question.asks {
        Asks::Sure => eprintln!("{}", question.items.join(" | ")),
        Asks::Keys => eprintln!("{}", keys(question)),
        _ => {}
    }
    let mut line = String::new();
    let read = io::stdin().lock().read_line(&mut line).ok()?;
    let answer = line.trim_end_matches(['\n', '\r']).to_string();
    let fits = question.asks != Asks::Sure || question.items.contains(&answer);
    (read > 0 && fits).then_some(answer)
}

pub fn with<R>(work: impl FnOnce(&Talk) -> R) -> R {
    work(&Talk {
        say: &say,
        show: &code::show,
        ask: &ask,
        stopped: &|| false,
    })
}
