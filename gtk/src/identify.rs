use std::time::Duration;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::look::{self, Edge, Layer};
use solanum_common::words::t;

const ID: &str = "org.solanumos.Settings.Identify";
const SHOWN: Duration = Duration::from_secs(4);

fn words(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label
}

fn about(monitor: &gdk::Monitor) -> String {
    let known = [monitor.manufacturer(), monitor.model()];
    let known: Vec<String> = known
        .into_iter()
        .flatten()
        .map(|word| word.to_string())
        .filter(|word| word != "Unknown")
        .collect();
    known.join(" ")
}

fn name(app: &gtk::Application, monitor: &gdk::Monitor) {
    let window = gtk::ApplicationWindow::new(app);
    window.add_css_class("identify");
    look::layer(&window, Layer::Dock(Edge::Top), Some(monitor));
    let connector = monitor.connector().unwrap_or_default();
    let size = monitor.geometry();
    let size = t("%s × %s", &[&size.width(), &size.height()]);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
    column.append(&words(&connector, "title"));
    let about = about(monitor);
    if !about.is_empty() {
        column.append(&words(&about, "label"));
    }
    column.append(&words(&size, "help"));
    window.set_child(Some(&column));
    window.present();
}

pub fn run() -> glib::ExitCode {
    let app = gtk::Application::builder().application_id(ID).build();
    look::start(&app, "settings");
    app.connect_activate(|app| {
        if !app.windows().is_empty() {
            return;
        }
        let Some(display) = gdk::Display::default() else {
            return;
        };
        for monitor in display.monitors().iter::<gdk::Monitor>().flatten() {
            name(app, &monitor);
        }
        let app = app.clone();
        glib::timeout_add_local_once(SHOWN, move || app.quit());
    });
    app.run_with_args::<&str>(&[])
}
