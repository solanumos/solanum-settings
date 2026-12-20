use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;

pub fn caption(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label
}

pub fn window(
    parent: &gtk::ApplicationWindow,
    title: &str,
    content: &impl IsA<gtk::Widget>,
) -> gtk::Window {
    let window: gtk::Window = glib::Object::builder()
        .property("accessible-role", gtk::AccessibleRole::Dialog)
        .property("transient-for", parent)
        .property("destroy-with-parent", true)
        .property("modal", true)
        .property("resizable", false)
        .property("title", title)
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
    column.append(&caption(title, "title"));
    column.append(content);
    column.append(&back);
    window.set_child(Some(&column));
    GtkWindowExt::set_focus(&window, Some(&back));
    window
}

pub fn keys(window: &gtk::Window) -> gtk::EventControllerKey {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    window.add_controller(keys.clone());
    keys
}

pub fn open(parent: &gtk::ApplicationWindow, title: &str, content: &impl IsA<gtk::Widget>) {
    let window = window(parent, title, content);
    let closes = window.downgrade();
    keys(&window).connect_key_pressed(move |_, key, _, _| {
        let leaving = matches!(key, gdk::Key::Escape | gdk::Key::question);
        let window = closes.upgrade().filter(|_| leaving);
        if let Some(window) = &window {
            window.close();
        }
        glib::Propagation::from(window.is_some())
    });
    window.present();
}
