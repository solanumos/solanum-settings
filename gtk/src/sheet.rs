use settings_core::keys::SHEET;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::words::t;

use crate::dialog::{self, caption};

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

pub fn asked(parent: &gtk::ApplicationWindow) -> bool {
    let typing = gtk::prelude::RootExt::focus(parent)
        .is_some_and(|focus| focus.is::<gtk::Editable>() || focus.is::<gtk::TextView>());
    if !typing {
        dialog::open(parent, &t("Keys", &[]), &table());
    }
    !typing
}
