use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use solanum_common::look::Frame;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::words::t;

use crate::find::classed;

pub const PATIENCE: Duration = Duration::from_secs(5);

pub struct Start {
    stand: gtk::DrawingArea,
    until: Cell<Option<Instant>>,
    drawn: Cell<bool>,
    sent: RefCell<Option<String>>,
}

impl Start {
    pub fn on(frame: &Frame) -> Start {
        let stand = gtk::DrawingArea::builder()
            .accessible_role(gtk::AccessibleRole::Group)
            .focusable(true)
            .can_focus(false)
            .build();
        let title = classed::<gtk::Label>(frame.widget(), "title");
        let words = title.and_then(|title| title.parent());
        words
            .and_downcast::<gtk::Box>()
            .iter()
            .for_each(|words| words.append(&stand));
        frame.hints(&stand, &[("?", &t("keys", &[]))]);
        Start {
            stand,
            until: Cell::new(None),
            drawn: Cell::new(false),
            sent: RefCell::default(),
        }
    }

    pub fn begin(&self, sent: Option<&str>) {
        self.until.set(Some(Instant::now() + PATIENCE));
        self.sent.replace(sent.map(str::to_string));
    }

    pub fn drawn(&self) {
        self.drawn.set(true);
        if self.pending() {
            self.until.set(Some(Instant::now() + PATIENCE));
        }
    }

    pub fn hurry(&self) {
        self.drawn.set(true);
        self.until.set(Some(Instant::now()));
        self.sent.take();
    }

    pub fn over(&self) {
        self.until.set(None);
        self.sent.take();
        self.stand.set_can_focus(self.stands());
    }

    pub fn pending(&self) -> bool {
        self.until.get().is_some()
    }

    pub fn late(&self) -> bool {
        let until = self.until.get();
        until.is_none_or(|until| self.drawn.get() && Instant::now() >= until)
    }

    pub fn sent(&self) -> Option<String> {
        self.sent.borrow().clone()
    }

    pub fn stands(&self) -> bool {
        self.stand.is_focus()
    }

    pub fn wait(&self, page: &str) {
        self.stand
            .update_property(&[gtk::accessible::Property::Label(page)]);
        if !self.stands() {
            self.stand.set_can_focus(true);
            self.stand.grab_focus();
        }
    }
}
