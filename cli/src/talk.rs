use std::io::{self, BufRead, IsTerminal};

use settings_core::job::Talk;
use settings_core::question::{Asks, Question};
use solanum_common::events::{Event, Kind};
use solanum_common::words::t;

use crate::code;

fn say(event: Event) {
    match event.kind {
        Kind::Warn => eprintln!("{}", event.text),
        Kind::Fail | Kind::Progress | Kind::Log => {}
        _ => println!("{}", event.text),
    }
}

pub fn ask(question: &Question) -> Option<String> {
    let secret = question.asks == Asks::Password;
    if secret && io::stdin().is_terminal() {
        let words = t("Give the password on standard input, not here", &[]);
        eprintln!("solanum-settings: {words}");
        return None;
    }
    eprintln!("{}", question.text);
    if question.asks == Asks::Sure {
        eprintln!("{}", question.items.join(" | "));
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
