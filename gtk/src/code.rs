use settings_core::job::Code;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;

use crate::dialog::{self, caption};

const SIZE: i32 = 240;
const QUIET: usize = 4;

fn drawn(rows: Vec<String>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(SIZE)
        .content_height(SIZE)
        .halign(gtk::Align::Center)
        .build();
    area.set_draw_func(move |_, cr, width, height| {
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.paint().ok();
        cr.set_source_rgb(0.0, 0.0, 0.0);
        let room = width.min(height);
        let cells = (rows.len() + 2 * QUIET).max(1) as i32;
        let cell = (room / cells).max(1);
        let edge = (room - cell * cells) / 2;
        let at = |at: usize| f64::from(edge + cell * (at + QUIET) as i32);
        for (y, row) in rows.iter().enumerate() {
            for (x, _) in row.bytes().enumerate().filter(|(_, dark)| *dark == b'1') {
                cr.rectangle(at(x), at(y), cell.into(), cell.into());
            }
        }
        cr.fill().ok();
    });
    area
}

pub fn open(parent: &gtk::ApplicationWindow, code: Code) {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 16);
    column.append(&drawn(code.rows));
    for (label, value) in &code.words {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        line.append(&caption(label, "help"));
        let value = caption(value, "code");
        value.set_selectable(true);
        line.append(&value);
        column.append(&line);
    }
    dialog::open(parent, &code.title, &column);
}
