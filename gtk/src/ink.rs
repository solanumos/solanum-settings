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
