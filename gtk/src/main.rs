mod rows;
mod window;

use std::cell::RefCell;
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, glib};
use solanum_common::{log, look, words};

use window::Window;

const ID: &str = "org.solanumos.Settings";

thread_local! {
    static OPEN: RefCell<Option<Rc<Window>>> = const { RefCell::new(None) };
}

pub fn open() -> Option<Rc<Window>> {
    OPEN.with(|open| open.borrow().clone())
}

fn show(app: &gtk::Application) {
    let window = open().unwrap_or_else(|| {
        let window = Window::open(app);
        OPEN.with(|open| open.replace(Some(window.clone())));
        window
    });
    window.present();
}

fn main() -> glib::ExitCode {
    log::start("solanum-settings-gtk");
    words::start("settings");
    let app = gtk::Application::builder().application_id(ID).build();
    look::start(&app, "settings");
    app.connect_activate(show);
    app.connect_shutdown(|_| OPEN.with(|open| drop(open.take())));
    app.run()
}
