mod aim;
mod answer;
mod ask;
mod burst;
mod chord;
mod code;
mod dialog;
mod entry;
mod facts;
mod find;
mod flow;
mod front;
mod graph;
mod identify;
mod ink;
mod items;
mod line;
mod long;
mod many;
mod notice;
mod print;
mod rows;
mod run;
mod share;
mod sheet;
mod start;
mod strip;
mod tiles;
mod window;

use std::cell::RefCell;
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::rc::Rc;

use settings_core::pages;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gio, glib};
use solanum_common::words::t;
use solanum_common::{log, look, words};

use window::Window;

const ID: &str = "org.solanumos.Settings";
const USAGE: &str = "usage: solanum-settings-gtk [open PAGE [ROW] | identify]";
const REFUSED: i32 = 2;
const READERS: &str = "GTK_A11Y";
const BUS_WAIT: i32 = 3000;

thread_local! {
    static OPEN: RefCell<Option<Rc<Window>>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct Place {
    page: Option<String>,
    row: Option<String>,
}

pub fn open() -> Option<Rc<Window>> {
    OPEN.with(|open| open.borrow().clone())
}

fn readers_bus() -> bool {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE);
    let name = "org.a11y.Bus";
    bus.is_ok_and(|bus| {
        bus.call_sync(
            Some(name),
            "/org/a11y/bus",
            name,
            "GetAddress",
            None,
            None,
            gio::DBusCallFlags::NONE,
            BUS_WAIT,
            gio::Cancellable::NONE,
        )
        .is_ok()
    })
}

fn without_readers() {
    if std::env::var_os(READERS).is_some() || readers_bus() {
        return;
    }
    let again = std::env::current_exe().map(|program| {
        Command::new(program)
            .args(std::env::args_os().skip(1))
            .env(READERS, "none")
            .exec()
    });
    log::warn(format_args!(
        "there's no accessibility bus, and Settings couldn't start without one: {}",
        again.unwrap_or_else(|error| error)
    ));
}

fn place(args: Vec<OsString>) -> Result<Place, String> {
    let words: Vec<String> = args
        .iter()
        .skip(1)
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] => Ok(Place::default()),
        ["open", page, row @ ..] if row.len() <= 1 => match pages::find(page) {
            Some(_) => Ok(Place {
                page: Some(page.to_string()),
                row: row.first().map(|row| row.to_string()),
            }),
            None => Err(t("There's no page %s", &[page])),
        },
        _ => Err(USAGE.to_string()),
    }
}

fn show(app: &gtk::Application, place: &Place) {
    let before = open();
    let window = before.clone().unwrap_or_else(|| {
        let window = Window::open(app);
        OPEN.with(|open| open.replace(Some(window.clone())));
        window
    });
    if let Some(page) = &place.page {
        window.go(page, place.row.as_deref());
    }
    window.present();
    if before.is_some() {
        front::come();
    }
}

fn main() -> glib::ExitCode {
    log::start("solanum-settings-gtk");
    words::start("settings");
    let args: Vec<OsString> = std::env::args_os().collect();
    let identifies = args.len() == 2 && args[1] == "identify";
    if let (false, Err(why)) = (identifies, place(args)) {
        eprintln!("solanum-settings-gtk: {why}");
        return glib::ExitCode::from(REFUSED);
    }
    without_readers();
    if identifies {
        return identify::run();
    }
    glib::set_prgname(Some(ID));
    let app = gtk::Application::builder()
        .application_id(ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    look::start(&app, "settings");
    app.connect_command_line(|app, line| {
        show(app, &place(line.arguments()).unwrap_or_default());
        0
    });
    app.connect_shutdown(|_| OPEN.with(|open| drop(open.take())));
    app.run()
}
