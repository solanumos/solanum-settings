use std::io::{self, BufRead, IsTerminal};

use settings_core::job::Talk;
use solanum_common::events::{Event, Kind};
use solanum_common::words::t;

fn say(event: Event) {
    match event.kind {
        Kind::Warn => eprintln!("{}", event.text),
        Kind::Fail | Kind::Progress | Kind::Log => {}
        _ => println!("{}", event.text),
    }
}

pub fn ask(event: &Event) -> Option<String> {
    let secret = event.kind == Kind::Password;
    if secret && io::stdin().is_terminal() {
        let words = t("Give the password on standard input, not here", &[]);
        eprintln!("solanum-settings: {words}");
        return None;
    }
    eprintln!("{}", event.text);
    if event.kind == Kind::Choose {
        eprintln!("{}", event.items.join(" | "));
    }
    let mut line = String::new();
    let read = io::stdin().lock().read_line(&mut line).ok()?;
    let answer = line.trim_end_matches(['\n', '\r']).to_string();
    let fits = event.kind != Kind::Choose || event.items.contains(&answer);
    (read > 0 && fits).then_some(answer)
}

pub fn with<R>(work: impl FnOnce(&Talk) -> R) -> R {
    work(&Talk {
        say: &say,
        ask: &ask,
        stopped: &|| false,
    })
}
