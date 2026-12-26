use std::cell::RefCell;
use std::rc::Rc;

use settings_core::question::leaves;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;

use crate::flow::grown;

const WIDE: i32 = 400;
const EDGES: i32 = 32;

pub type Answer = Rc<dyn Fn(Option<String>)>;

pub fn caption(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label
}

fn wide(parent: &gtk::ApplicationWindow) -> i32 {
    let (usual, room) = (grown(parent, WIDE), parent.width() - EDGES);
    if room > 0 { usual.min(room) } else { usual }
}

fn built(
    parent: &gtk::ApplicationWindow,
    [title, class, leave]: [&str; 3],
    content: &impl IsA<gtk::Widget>,
) -> (gtk::Window, gtk::Box) {
    let window: gtk::Window = glib::Object::builder()
        .property("accessible-role", gtk::AccessibleRole::Dialog)
        .property("transient-for", parent)
        .property("destroy-with-parent", true)
        .property("modal", true)
        .property("resizable", false)
        .property("title", title)
        .build();
    window.add_css_class("dialog");
    let back = gtk::Button::with_label(leave);
    let closes = window.downgrade();
    back.connect_clicked(move |_| {
        if let Some(window) = closes.upgrade() {
            window.close();
        }
    });
    let heading = caption(title, class);
    heading.set_wrap(true);
    heading.set_max_width_chars(1);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.set_size_request(wide(parent), -1);
    column.append(&heading);
    if !content.has_css_class("rest") {
        content.as_ref().set_margin_top(16);
    }
    column.append(content);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    buttons.add_css_class("buttons");
    buttons.set_halign(gtk::Align::End);
    buttons.append(&back);
    column.append(&buttons);
    window.set_child(Some(&column));
    GtkWindowExt::set_focus(&window, Some(&back));
    (window, buttons)
}

pub fn window(
    parent: &gtk::ApplicationWindow,
    [title, leave]: [&str; 2],
    content: &impl IsA<gtk::Widget>,
) -> (gtk::Window, gtk::Box) {
    built(parent, [title, "question", &leaves(leave)], content)
}

pub fn keys(window: &gtk::Window) -> gtk::EventControllerKey {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    window.add_controller(keys.clone());
    keys
}

pub fn closes_on(window: &gtk::Window, leaving: &'static [gdk::Key]) {
    let closes = window.downgrade();
    keys(window).connect_key_pressed(move |_, key, _, _| {
        let window = closes.upgrade().filter(|_| leaving.contains(&key));
        if let Some(window) = &window {
            window.close();
        }
        glib::Propagation::from(window.is_some())
    });
}

pub fn once(window: &gtk::Window, answered: impl FnOnce(Option<String>) + 'static) -> Answer {
    let answered = RefCell::new(Some(answered));
    let answer: Answer = Rc::new(move |text| {
        let answered = answered.take();
        if let Some(answered) = answered {
            answered(text);
        }
    });
    let left = answer.clone();
    window.connect_close_request(move |_| {
        left(None);
        glib::Propagation::Proceed
    });
    answer
}

pub fn open(parent: &gtk::ApplicationWindow, title: &str, content: &impl IsA<gtk::Widget>) {
    let (window, _) = built(parent, [title, "title", &t("Close", &[])], content);
    closes_on(&window, &[gdk::Key::Escape, gdk::Key::question]);
    window.present();
}
