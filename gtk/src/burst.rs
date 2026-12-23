use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;

use crate::ink::{UNIT, dip, square};

const SIDE: i32 = 32;
const PIXELS: [u32; SIDE as usize] = [
    0x00000000, 0x00080000, 0x00080200, 0x00040200, 0x01040400, 0x00820400, 0x00820400, 0x00430808,
    0x00430830, 0x002f1040, 0x00292180, 0x0011c300, 0x00083600, 0x00081900, 0x00100906, 0x00d00ff8,
    0x1ff00b80, 0x60500800, 0x00480000, 0x004c0800, 0x00531800, 0x00616600, 0x00c31300, 0x01831180,
    0x02031080, 0x04020840, 0x00020820, 0x00040410, 0x00040008, 0x00080000, 0x00080000, 0x00000000,
];

pub fn burst() -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(SIDE * UNIT)
        .content_height(SIDE * UNIT)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    area.set_draw_func(|area, cr, _, _| {
        dip(area, cr);
        for (y, row) in (0..).zip(PIXELS) {
            for x in (0..SIDE).filter(|x| (row >> (SIDE - 1 - x)) & 1 == 1) {
                square(cr, x, y);
            }
        }
        cr.fill().ok();
    });
    area
}
