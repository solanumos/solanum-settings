use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use solanum_common::status::Status;
use solanum_common::words::t;

use crate::cups::{self, Found, Job, Now, Printer, State};
use crate::desktop;
use crate::here::on_path;
use crate::job::{self, Call};
use crate::list::{Action, Item};
use crate::own::{Live, Own};
use crate::values::YES;
use crate::{json, software};

const TESTS: [&str; 2] = [
    "/usr/share/cups/data/default-testpage.pdf",
    "/usr/share/cups/data/testprint",
];
const KEPT: Duration = Duration::from_secs(60);
const KB: u64 = 1024;

pub const ROWS: &[Own] = &[Own {
    name: "printers.older",
    here: || software::offers(on_path("system-config-printer")),
    get: || Ok(String::new()),
    set: |_| desktop::start(software::PROGRAM, &["open", "extras"]),
    choices: None,
}];

pub const LISTS: &[Live] = &[
    Live {
        name: "printers.yours",
        here: cups::here,
        read: || {
            let now = Now::read()?;
            Ok(now.printers.iter().map(printer).collect())
        },
        inside: Some(inside),
        act,
    },
    Live {
        name: "printers.found",
        here: || cups::here() && on_path("ippfind"),
        read: near,
        inside: None,
        act: act_on_found,
    },
    Live {
        name: "printers.queue",
        here: cups::here,
        read: || Ok(Now::read()?.jobs.iter().map(waiting).collect()),
        inside: None,
        act: |call| cups::ask(&["cancel", call.item]),
    },
];

static FOUND: Mutex<Option<(Instant, Vec<Found>)>> = Mutex::new(None);

fn titled(name: &str) -> String {
    name.replace('_', " ")
}

fn label(name: &str, options: &HashMap<String, String>) -> String {
    let given = options.get("printer-info").filter(|info| !info.is_empty());
    titled(given.map_or(name, String::as_str))
}

fn printer(printer: &Printer) -> Item {
    let options = cups::options(&printer.name);
    let mut words = vec![match printer.state {
        State::Ready => t("Ready", &[]),
        State::Printing => t("Printing", &[]),
        State::Paused => t("Paused: what you print waits", &[]),
    }];
    let ink = cups::ink(&options).into_iter();
    words.extend(ink.map(|(name, level)| format!("{name} {level}%")));
    let usual = if printer.usual {
        t("Default", &[])
    } else {
        String::new()
    };
    let mut item = Item::new(&printer.name, &label(&printer.name, &options))
        .now(&usual)
        .detail(&words.join(", "))
        .does(Action::inside(&t("Open", &[])));
    item.mark = (printer.state == State::Paused).then_some(Status::Warn);
    item
}

fn inside(name: &str) -> Result<Vec<Item>, String> {
    let now = Now::read()?;
    let printer = now.printers.iter().find(|printer| printer.name == name);
    let printer = printer.ok_or_else(|| t("There's no printer called %s", &[&name]))?;
    let mut items = Vec::new();
    let (chosen, sizes) = cups::papers(name);
    if !sizes.is_empty() {
        let sizes = sizes.into_iter().map(|size| (size.clone(), size));
        let paper = Item::choice("paper", &t("Paper", &[]), sizes.collect(), &chosen);
        items.push(paper.detail(&t("What it prints on, for you", &[])));
    }
    let on = printer.state != State::Paused;
    let prints = Item::toggle("prints", &t("Prints", &[]), on);
    items.push(prints.detail(&t("Off, what's sent to it waits, for everyone", &[])));
    if !printer.usual {
        let usual = Item::new("default", &t("Default printer", &[]));
        let usual = usual.detail(&t("The one apps start with, for you", &[]));
        items.push(usual.does(Action::new("default", &t("Make it this one", &[]))));
    }
    if tests().is_some() {
        let test = Item::new("test", &t("Test page", &[]));
        let test = test.detail(&t("One page that shows its colours and edges", &[]));
        items.push(test.does(Action::new("test", &t("Print it", &[]))));
    }
    let question = t("Remove %s for everyone on this computer?", &[&name]);
    let remove = Action::new("remove", &t("Remove", &[])).sure(&question);
    let this = Item::new("remove", &t("This printer", &[]));
    items.push(this.detail(&printer.address).does(remove));
    Ok(items)
}

fn tests() -> Option<&'static str> {
    TESTS.into_iter().find(|file| Path::new(file).is_file())
}

fn own(program: &str, args: &[&str]) -> Result<(), String> {
    job::plain(&json::command(program, args), None)
}

fn act(call: &Call) -> Result<(), String> {
    let name = call.item;
    match call.action {
        "add" => cups::add_at(call.text),
        "paper" => own(
            "lpoptions",
            &["-p", name, "-o", &format!("PageSize={}", call.text)],
        ),
        "prints" if call.text == YES => cups::ask(&["resume", name]),
        "prints" => cups::ask(&["pause", name]),
        "default" => own("lpoptions", &["-d", name]),
        "test" => match tests() {
            Some(file) => own("lp", &["-d", name, "-t", &t("Test page", &[]), file]),
            None => Err(t("CUPS's test page isn't on this computer", &[])),
        },
        _ => cups::ask(&["remove", name]),
    }
}

fn seen(again: bool) -> Result<Vec<Found>, String> {
    let mut kept = FOUND.lock().unwrap_or_else(PoisonError::into_inner);
    let fresh = kept
        .as_ref()
        .filter(|(at, _)| !again && at.elapsed() < KEPT);
    if let Some((_, found)) = fresh {
        return Ok(found.clone());
    }
    let found = cups::look()?;
    *kept = Some((Instant::now(), found.clone()));
    Ok(found)
}

fn near() -> Result<Vec<Item>, String> {
    let found = seen(false)?;
    let now = Now::read()?;
    let added = |each: &Found| {
        let mut yours = now.printers.iter();
        yours.any(|printer| printer.address == each.address || printer.name == each.queue)
    };
    let new = found.iter().filter(|each| !added(each));
    Ok(new.map(found_item).collect())
}

fn found_item(found: &Found) -> Item {
    let place = cups::near(&found.address).map(str::to_string);
    let place = place.unwrap_or_else(|| t("On this computer, by USB", &[]));
    let item = Item::new(&found.queue, &titled(&found.name)).detail(&place);
    item.does(Action::new("add", &t("Add", &[])))
}

fn act_on_found(call: &Call) -> Result<(), String> {
    if call.action == "look" {
        return seen(true).map(drop);
    }
    let found = seen(false)?;
    let found = found.iter().find(|each| each.queue == call.item);
    let found = found.ok_or_else(|| t("%s isn't there any more", &[&call.item]))?;
    cups::add(&found.name, &found.address)
}

fn size(bytes: u64) -> String {
    match bytes {
        _ if bytes >= KB * KB => format!("{:.1} MB", bytes as f64 / (KB * KB) as f64),
        _ if bytes >= KB => format!("{} kB", bytes / KB),
        _ => format!("{bytes} B"),
    }
}

fn waiting(job: &Job) -> Item {
    let (name, number) = job.id.rsplit_once('-').unwrap_or((&job.id, ""));
    let words = [
        t("Job %s", &[&number]),
        job.owner.clone(),
        size(job.bytes),
        job.when.clone(),
    ];
    let label = label(name, &cups::options(name));
    let item = Item::new(&job.id, &label).detail(&words.join(", "));
    item.does(Action::new("cancel", &t("Cancel", &[])))
}
