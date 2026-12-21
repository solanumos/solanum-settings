use std::cell::Cell;
use std::rc::Rc;

use settings_core::list::WHOLE;
use solanum_common::look;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;

const UNIT: i32 = 4;
const HIGH: i32 = 2;

pub struct Share {
    area: gtk::DrawingArea,
    part: Rc<Cell<u16>>,
}

fn filled(part: u16, across: i32) -> i32 {
    let cells = (i32::from(part) * across + i32::from(WHOLE) / 2) / i32::from(WHOLE);
    cells.clamp(i32::from(part > 0), across.max(1))
}

fn paint(area: &gtk::DrawingArea, cr: &gtk::cairo::Context, width: i32, part: u16) {
    let colour = area.color();
    cr.set_source_rgba(
        colour.red().into(),
        colour.green().into(),
        colour.blue().into(),
        colour.alpha().into(),
    );
    let across = width / UNIT;
    let used = filled(part, across);
    cr.rectangle(0.0, 0.0, (used * UNIT).into(), (HIGH * UNIT).into());
    for x in (used..across).filter(|x| x % 2 == 1) {
        let top = (HIGH - 1) * UNIT;
        cr.rectangle((x * UNIT).into(), top.into(), UNIT.into(), UNIT.into());
    }
    cr.fill().ok();
}

impl Share {
    pub fn below(row: &look::Row) -> Share {
        let area = gtk::DrawingArea::builder()
            .content_height(HIGH * UNIT)
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        let part: Rc<Cell<u16>> = Rc::default();
        let shown = part.clone();
        area.set_draw_func(move |area, cr, width, _| paint(area, cr, width, shown.get()));
        if let Some(column) = row.child().and_downcast::<gtk::Box>() {
            column.append(&area);
        }
        Share { area, part }
    }

    pub fn draw(&self, part: u16) {
        self.part.set(part);
        self.area.queue_draw();
    }
}
