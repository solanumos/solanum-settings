use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, glib};
use solanum_common::look::{self, Mark};
use solanum_common::status::Status;

const SHOWN: Duration = Duration::from_secs(12);

#[derive(Clone)]
pub struct Notice {
    root: gtk::Box,
    words: gtk::Label,
    hides: Rc<RefCell<Option<glib::SourceId>>>,
}

impl Notice {
    pub fn new() -> Notice {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        root.add_css_class("notice");
        root.add_css_class("inverted");
        root.set_visible(false);
        let words = gtk::Label::new(None);
        words.set_xalign(0.0);
        words.set_wrap(true);
        words.set_hexpand(true);
        let mark = Mark::new(Status::Fail);
        mark.widget().set_valign(gtk::Align::Center);
        root.append(mark.widget());
        root.append(&words);
        Notice {
            root,
            words,
            hides: Rc::default(),
        }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub fn say(&self, label: &str, why: &str) {
        self.hide();
        let text = format!("{label}: {why}");
        look::put(&self.words, &text);
        self.root.set_visible(true);
        self.root
            .announce(&text, gtk::AccessibleAnnouncementPriority::High);
        let (root, hides) = (self.root.clone(), self.hides.clone());
        let id = glib::timeout_add_local_once(SHOWN, move || {
            hides.take();
            root.set_visible(false);
        });
        self.hides.replace(Some(id));
    }

    pub fn hide(&self) {
        if let Some(waiting) = self.hides.take() {
            waiting.remove();
        }
        self.root.set_visible(false);
    }
}
