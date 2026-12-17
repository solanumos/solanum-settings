mod rows;
mod window;

use std::cell::RefCell;
use std::ffi::OsString;
use std::rc::Rc;

use settings_core::pages;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gio, glib};
use solanum_common::words::t;
use solanum_common::{log, look, words};

use window::Window;

const ID: &str = "org.solanumos.Settings";
const USAGE: &str = "usage: solanum-settings-gtk [open PAGE [ROW]]";
const REFUSED: i32 = 2;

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
    let window = open().unwrap_or_else(|| {
        let window = Window::open(app);
        OPEN.with(|open| open.replace(Some(window.clone())));
        window
    });
    if let Some(page) = &place.page {
        window.go(page, place.row.as_deref());
    }
    window.present();
}

fn main() -> glib::ExitCode {
    log::start("solanum-settings-gtk");
    words::start("settings");
    if let Err(why) = place(std::env::args_os().collect()) {
        eprintln!("solanum-settings-gtk: {why}");
        return glib::ExitCode::from(REFUSED);
    }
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
