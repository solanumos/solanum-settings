use settings_core::keys::SHEET;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;

fn caption(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label
}

fn table() -> gtk::Grid {
    let grid = gtk::Grid::builder()
        .column_spacing(24)
        .row_spacing(8)
        .build();
    for (at, (keys, does)) in SHEET.iter().enumerate() {
        let caps = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        caps.set_valign(gtk::Align::Center);
        for key in keys.split_whitespace() {
            caps.append(&caption(key, "key"));
        }
        grid.attach(&caps, 0, at as i32, 1, 1);
        grid.attach(&caption(&t(does, &[]), "does"), 1, at as i32, 1, 1);
    }
    grid
}

fn open(parent: &gtk::ApplicationWindow) {
    let window: gtk::Window = glib::Object::builder()
        .property("accessible-role", gtk::AccessibleRole::Dialog)
        .property("transient-for", parent)
        .property("destroy-with-parent", true)
        .property("modal", true)
        .property("resizable", false)
        .property("title", t("Keys", &[]))
        .build();
    window.add_css_class("dialog");
    let back = gtk::Button::with_label(&t("Go back", &[]));
    back.set_halign(gtk::Align::End);
    let closes = window.downgrade();
    back.connect_clicked(move |_| {
        if let Some(window) = closes.upgrade() {
            window.close();
        }
    });
    let column = gtk::Box::new(gtk::Orientation::Vertical, 16);
    column.append(&caption(&t("Keys", &[]), "title"));
    column.append(&table());
    column.append(&back);
    window.set_child(Some(&column));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let closes = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        let leaving = matches!(key, gdk::Key::Escape | gdk::Key::question);
        let window = closes.upgrade().filter(|_| leaving);
        if let Some(window) = &window {
            window.close();
        }
        glib::Propagation::from(window.is_some())
    });
    window.add_controller(keys);
    window.present();
    back.grab_focus();
}

pub fn asked(parent: &gtk::ApplicationWindow) -> bool {
    let typing = gtk::prelude::RootExt::focus(parent)
        .is_some_and(|focus| focus.is::<gtk::Editable>() || focus.is::<gtk::TextView>());
    if !typing {
        open(parent);
    }
    !typing
}
