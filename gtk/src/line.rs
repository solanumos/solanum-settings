use std::cell::RefCell;

use settings_core::said::Said;
use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;

pub struct Line {
    pub widget: look::Row,
    said: RefCell<Said>,
}

impl Line {
    pub fn new(widget: look::Row, help: &str) -> Line {
        let line = Line {
            widget,
            said: RefCell::new(Said::new(help)),
        };
        line.tell();
        line
    }

    fn tell(&self) {
        let said = self.said.borrow();
        self.widget.clone().help(said.words());
        self.widget.status(said.status());
    }

    fn keep(&self, change: impl FnOnce(&mut Said) -> bool) {
        let changed = change(&mut self.said.borrow_mut());
        if changed {
            self.tell();
        }
    }

    pub fn focused(&self) -> bool {
        self.widget.is_focus() || self.widget.focus_child().is_some()
    }

    pub fn arrive(&self) -> bool {
        let row = &self.widget;
        let acts = row.is_mapped() && row.is_activatable() && row.is_sensitive();
        acts && (self.focused() || row.grab_focus())
    }

    pub fn describe(&self, help: &str) {
        self.keep(|said| said.describe(help));
    }

    pub fn mark(&self, mark: Option<Status>) {
        self.keep(|said| said.mark(mark));
    }

    pub fn unread(&self, why: &str) {
        self.keep(|said| said.unread(why));
    }

    pub fn waits(&self) -> bool {
        self.said.borrow().waits()
    }

    pub fn wait(&self, words: &str) {
        self.keep(|said| said.wait(words));
    }

    pub fn end(&self, failed: &str) {
        self.keep(|said| said.end(failed));
    }
}
