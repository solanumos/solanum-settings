use std::cell::RefCell;
use std::rc::Rc;

use settings_core::list::Bar;
use solanum_common::look;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;

use crate::ink::{UNIT, dip, square};

const ROWS: i32 = 25;

type Bars = Vec<Option<Bar>>;

pub struct Graph {
    area: gtk::DrawingArea,
    bars: Rc<RefCell<Bars>>,
}

fn lit(bar: Bar, x: i32, up: i32) -> bool {
    let high = (i32::from(bar.level) * ROWS + 50) / 100;
    up < high.max(1) && (!bar.charging || (x + up) % 2 == 0)
}

fn paint(area: &gtk::DrawingArea, cr: &gtk::cairo::Context, bars: &Bars) {
    dip(area, cr);
    for (x, bar) in (0..).zip(bars) {
        let Some(bar) = *bar else {
            continue;
        };
        for up in (0..ROWS).filter(|up| lit(bar, x, *up)) {
            square(cr, x, ROWS - 1 - up);
        }
    }
    cr.fill().ok();
}

impl Graph {
    pub fn below(row: &look::Row) -> Graph {
        let area = gtk::DrawingArea::new();
        area.set_content_height(ROWS * UNIT);
        area.set_halign(gtk::Align::Start);
        area.add_css_class("graph");
        let bars: Rc<RefCell<Bars>> = Rc::default();
        let shown = bars.clone();
        area.set_draw_func(move |area, cr, _, _| paint(area, cr, &shown.borrow()));
        if let Some(column) = row.child().and_downcast::<gtk::Box>() {
            column.append(&area);
        }
        Graph { area, bars }
    }

    pub fn draw(&self, bars: &[Option<Bar>]) {
        self.area.set_content_width(bars.len() as i32 * UNIT);
        self.bars.replace(bars.to_vec());
        self.area.queue_draw();
    }
}
