use solanum_common::look;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;

pub struct Share(gtk::ProgressBar);

impl Share {
    pub fn below(row: &look::Row) -> Share {
        let bar = gtk::ProgressBar::builder()
            .hexpand(true)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        if let Some(column) = row.child().and_downcast::<gtk::Box>() {
            column.append(&bar);
        }
        Share(bar)
    }

    pub fn draw(&self, part: f64) {
        self.0.set_fraction(part);
        self.0.set_visible(true);
    }

    pub fn hide(&self) {
        self.0.set_visible(false);
    }
}
