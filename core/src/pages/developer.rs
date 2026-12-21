use solanum_common::run;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::here::on_path;
use crate::job::Call;
use crate::list::{Action, Item};
use crate::logs::{self, Line, Program};
use crate::own::Live;
use crate::ssh::{self, Key};
use crate::{clock, device};

const TERMINAL: &str = "solanum-terminal";
const AGENT: &str = "agent";
const COPIER: &str = "wl-copy";
const SHOWN: usize = 30;

pub const LISTS: &[Live] = &[
    Live {
        name: "developer.keys",
        here: || on_path(ssh::MAKER),
        read: || Ok(keys()),
        inside: None,
        act,
    },
    Live {
        name: "developer.logs",
        here: || on_path(logs::PROGRAM),
        read: || Ok(logs::programs()?.iter().map(program).collect()),
        inside: Some(|name| {
            Ok(logs::of(name, SHOWN)?
                .iter()
                .enumerate()
                .map(line)
                .collect())
        }),
        act: |call| {
            let program = format!("--identifier={}", call.item);
            terminal(&[logs::PROGRAM, "--boot", "--pager-end", &program])
        },
    },
];

fn terminal(command: &[&str]) -> Result<(), String> {
    run::detach(TERMINAL, command).map_err(|error| t("%s didn't start: %s", &[&TERMINAL, &error]))
}

fn key(key: &Key, running: bool) -> Item {
    let name = key.file.trim_end_matches(".pub");
    let words = [key.comment.as_str(), key.print.as_str()];
    let mut words: Vec<String> = words
        .into_iter()
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect();
    if !key.whole {
        words.push(t("its private half isn't here", &[]));
    }
    let kind = match key.held {
        true => t("%s, in the SSH agent", &[&key.kind]),
        false => key.kind.clone(),
    };
    let item = Item::new(&key.file, name)
        .detail(&words.join(", "))
        .value(&kind)
        .does(Action::new("copy", &t("Copy the public half", &[])));
    match running && key.whole && !key.held && on_path(TERMINAL) {
        true => item.does(Action::new("add", &t("Give it to the SSH agent", &[]))),
        false => item,
    }
}

fn agent(held: Option<&[String]>) -> Item {
    let item = Item::new(AGENT, &t("The SSH agent", &[]));
    let (value, words) = match held {
        Some(_) => (
            "Running",
            "It remembers a key's passphrase, so SSH asks once",
        ),
        None => ("Not running", "SSH asks for a key's passphrase each time"),
    };
    item.value(&t(value, &[])).detail(&t(words, &[]))
}

fn keys() -> Vec<Item> {
    let held = ssh::agent();
    let found = ssh::keys(held.as_deref().unwrap_or_default());
    let mut items: Vec<Item> = found.iter().map(|each| key(each, held.is_some())).collect();
    items.push(agent(held.as_deref()));
    items
}

fn make(name: &str) -> Result<(), String> {
    let folder = ssh::folder();
    let path = ssh::place(&folder, name.trim())?;
    ssh::ready(&folder)?;
    let login = std::env::var("USER").unwrap_or_default();
    let host = device::name().unwrap_or_default();
    let comment = format!("{login}@{host}");
    let path = path.display().to_string();
    terminal(&[ssh::MAKER, "-t", "ed25519", "-C", &comment, "-f", &path])
}

fn act(call: &Call) -> Result<(), String> {
    let folder = ssh::folder();
    match call.action {
        "make" => make(call.text),
        "add" => {
            let path = ssh::private(&folder, call.item)?;
            terminal(&[ssh::ADDER, &path.display().to_string()])
        }
        _ => {
            let text = ssh::public(&folder, call.item)?;
            run::detach(COPIER, &["--", &text])
                .map_err(|error| t("%s didn't start: %s", &[&COPIER, &error]))
        }
    }
}

fn program(program: &Program) -> Item {
    let last = clock::when(program.last);
    let words = "%d lines since the computer started, the last on %s";
    let item = Item::new(&program.name, &program.name)
        .detail(&t(words, &[&program.lines, &last]))
        .does(Action::inside(&t("Last lines", &[])));
    let mut item = match on_path(TERMINAL) {
        true => item.does(Action::new("open", &t("All of them, in a terminal", &[]))),
        false => item,
    };
    if program.warnings > 0 {
        item.mark = Some(Status::Warn);
        item = item.value(&t("Warnings: %d", &[&program.warnings]));
    }
    item
}

fn line((at, line): (usize, &Line)) -> Item {
    let mut item = Item::new(&at.to_string(), &line.text).value(&clock::when(line.at));
    item.mark = line.warns.then_some(Status::Warn);
    item
}
