use std::cell::{Cell, RefCell};

use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;

pub struct Line {
    pub widget: look::Row,
    help: RefCell<String>,
    said: RefCell<String>,
    failed: RefCell<String>,
    unread: RefCell<String>,
    mark: Cell<Option<Status>>,
    waiting: Cell<bool>,
}

impl Line {
    pub fn new(widget: look::Row, help: &str) -> Line {
        let line = Line {
            widget,
            help: RefCell::new(help.to_string()),
            said: RefCell::default(),
            failed: RefCell::default(),
            unread: RefCell::default(),
            mark: Cell::new(None),
            waiting: Cell::new(false),
        };
        line.tell();
        line
    }

    fn tell(&self) {
        let waiting = self.waiting.get();
        let failed = !waiting && !self.failed.borrow().is_empty();
        let (said, unread) = (self.said.borrow(), self.unread.borrow());
        let words = match (waiting, failed) {
            (true, _) if !said.is_empty() => said.clone(),
            (_, true) => self.failed.borrow().clone(),
            _ if !unread.is_empty() => unread.clone(),
            _ => self.help.borrow().clone(),
        };
        self.widget.clone().help(&words);
        self.widget.status(match (waiting, failed) {
            (true, _) => Some(Status::Running),
            (_, true) => Some(Status::Fail),
            _ => self.mark.get(),
        });
    }

    fn keep(&self, kept: &RefCell<String>, text: &str) {
        if kept.replace(text.to_string()) != text {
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
        self.keep(&self.help, help);
    }

    pub fn mark(&self, mark: Option<Status>) {
        if self.mark.replace(mark) != mark {
            self.tell();
        }
    }

    pub fn unread(&self, why: &str) {
        self.keep(&self.unread, why);
    }

    pub fn waits(&self) -> bool {
        self.waiting.get()
    }

    pub fn wait(&self, words: &str) {
        let waited = self.waiting.replace(true);
        if self.said.replace(words.to_string()) != words || !waited {
            self.tell();
        }
    }

    pub fn end(&self, failed: &str) {
        let waited = self.waiting.replace(false);
        if self.failed.replace(failed.to_string()) != failed || waited {
            self.tell();
        }
    }
}
