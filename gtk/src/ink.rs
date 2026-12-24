use solanum_common::look::gtk;
use solanum_common::look::gtk::cairo::{Antialias, Context};
use solanum_common::look::gtk::prelude::*;

pub const UNIT: i32 = 4;

pub fn dip(area: &gtk::DrawingArea, cr: &Context) {
    let colour = area.color();
    cr.set_antialias(Antialias::None);
    cr.set_source_rgba(
        colour.red().into(),
        colour.green().into(),
        colour.blue().into(),
        colour.alpha().into(),
    );
}

pub fn square(cr: &Context, x: i32, y: i32) {
    let [x, y] = [x, y].map(|at| f64::from(at * UNIT));
    cr.rectangle(x, y, UNIT.into(), UNIT.into());
}

pub fn dashes() -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    area.add_css_class("dashes");
    area.set_draw_func(|area, cr, wide, high| {
        dip(area, cr);
        let lit = |at: i32, all: i32| (at.min(all - 1 - at) + UNIT / 2) / UNIT % 2 == 0;
        let dot = |x: i32, y: i32| cr.rectangle(x.into(), y.into(), 1.0, 1.0);
        for x in (0..wide).filter(|x| lit(*x, wide)) {
            dot(x, 0);
            dot(x, high - 1);
        }
        for y in (0..high).filter(|y| lit(*y, high)) {
            dot(0, y);
            dot(wide - 1, y);
        }
        cr.fill().ok();
    });
    area
}
