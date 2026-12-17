use std::rc::Rc;

use settings_core::pages;
use settings_core::row::Row;
use solanum_common::look::Frame;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::words::t;

const WIDE: i32 = 1100;
const HIGH: i32 = 750;

pub struct Window {
    window: gtk::ApplicationWindow,
    frame: Frame,
    rows: Vec<Row>,
}

impl Window {
    pub fn open(app: &gtk::Application) -> Rc<Window> {
        let window = gtk::ApplicationWindow::new(app);
        window.set_title(Some(&t("Settings", &[])));
        window.set_default_size(WIDE, HIGH);
        let rows = settings_core::load().into_iter().filter(Row::here);
        let window = Rc::new(Window {
            window,
            frame: Frame::new(),
            rows: rows.collect(),
        });
        window.fill();
        window.window.set_child(Some(window.frame.widget()));
        window
    }

    fn fill(&self) {
        for page in pages::all() {
            if !self.rows.iter().any(|row| row.page == page.id) {
                continue;
            }
            let group = if page.group == page.label {
                String::new()
            } else {
                t(page.group, &[])
            };
            self.frame.group(&group);
            self.frame
                .page(page.id, &t(page.label, &[]), &t(page.help, &[]));
        }
    }

    pub fn present(&self) {
        self.window.present();
    }
}
