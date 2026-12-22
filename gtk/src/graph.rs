use std::cell::RefCell;
use std::rc::Rc;

use settings_core::list::Bar;
use solanum_common::look;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;

use crate::ink::{UNIT, dip, square};

const ROWS: usize = 25;

type Bars = Vec<Option<Bar>>;

pub struct Graph {
    area: gtk::DrawingArea,
    bars: Rc<RefCell<Bars>>,
}

fn paint(area: &gtk::DrawingArea, cr: &gtk::cairo::Context, bars: &Bars) {
    dip(area, cr);
    for (x, bar) in bars.iter().enumerate() {
        let Some(bar) = *bar else {
            continue;
        };
        for up in (0..ROWS).filter(|up| bar.lit(x, *up, ROWS)) {
            square(cr, x as i32, (ROWS - 1 - up) as i32);
        }
    }
    cr.fill().ok();
}

impl Graph {
    pub fn below(row: &look::Row) -> Graph {
        let area = gtk::DrawingArea::new();
        area.set_content_height(ROWS as i32 * UNIT);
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
