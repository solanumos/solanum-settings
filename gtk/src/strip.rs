use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, glib};

use crate::find::classed;

fn show_cursor(row: &look::Row) {
    let Some(chip) = classed::<gtk::Widget>(row, "cursor") else {
        return;
    };
    let view = chip.ancestor(gtk::Viewport::static_type());
    if let Some(view) = view.and_downcast::<gtk::Viewport>() {
        view.scroll_to(&chip, None);
    }
}

pub fn contain(row: &look::Row) {
    let Some(lines) = classed::<gtk::Box>(row, "lines") else {
        return;
    };
    let lines = std::iter::successors(lines.first_child(), |line| line.next_sibling());
    for line in lines.filter_map(|line| line.downcast::<gtk::Box>().ok()) {
        let Some(strip) = line.last_child() else {
            continue;
        };
        line.remove(&strip);
        let view = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .hexpand(true)
            .child(&strip)
            .build();
        line.append(&view);
    }
    let keys = gtk::EventControllerKey::new();
    let shown = row.downgrade();
    keys.connect_key_released(move |_, _, _, _| {
        let shown = shown.clone();
        glib::idle_add_local_once(move || {
            if let Some(row) = shown.upgrade() {
                show_cursor(&row);
            }
        });
    });
    row.add_controller(keys);
}
