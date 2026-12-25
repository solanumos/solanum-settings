use std::cell::{Cell, OnceCell, RefCell};

use settings_core::list::Item;
use settings_core::steps::{Steps, missed};
use solanum_common::events::Event;
use solanum_common::look;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::words::t;

use crate::dialog::caption;
use crate::entry::shared;
use crate::find::classed;
use crate::share::Share;

pub struct Answer {
    row: look::Row,
    words: Option<gtk::Label>,
    share: OnceCell<Share>,
    going: OnceCell<Share>,
    steps: RefCell<Steps>,
    missed: RefCell<Vec<String>>,
    stopping: Cell<bool>,
}

impl Answer {
    pub fn on(row: &look::Row, over: &str) -> Answer {
        row.add_css_class("answer");
        if !over.is_empty() {
            row.add_css_class("named");
        }
        let words = classed::<gtk::Label>(row, "label");
        if let Some(control) = classed::<gtk::Box>(row, "control") {
            control.set_valign(gtk::Align::Start);
        }
        if let Some(words) = &words {
            let text = words.parent().and_then(|title| title.parent());
            let text = text.and_downcast::<gtk::Box>().filter(|_| !over.is_empty());
            text.iter()
                .for_each(|text| text.prepend(&caption(over, "heading")));
        }
        Answer {
            row: row.clone(),
            words,
            share: OnceCell::new(),
            going: OnceCell::new(),
            steps: RefCell::default(),
            missed: RefCell::default(),
            stopping: Cell::new(false),
        }
    }

    pub fn placed(&self) {
        self.words.iter().for_each(|label| label.set_hexpand(false));
    }

    pub fn offer(&self, offers: bool) {
        let control = classed::<gtk::Box>(&self.row, "control");
        control
            .iter()
            .for_each(|control| control.set_visible(offers));
    }

    pub fn wait(&self, words: &str) {
        self.words.iter().for_each(|label| label.set_text(words));
    }

    pub fn tell(&self, item: &Item) {
        let words = match item.value.is_empty() {
            true => &item.label,
            false => &item.value,
        };
        self.words.iter().for_each(|label| label.set_text(words));
        self.row
            .update_property(&[gtk::accessible::Property::Label(words)]);
        if let Some(part) = item.share {
            let share = self.share.get_or_init(|| Share::below(&self.row));
            share.draw(shared(part));
        }
    }

    pub fn begin(&self) {
        self.steps.take();
        self.missed.take();
        self.stopping.set(false);
        self.row.set(&t("Stop", &[]));
    }

    pub fn hear(&self, event: &Event) -> String {
        let mut steps = self.steps.borrow_mut();
        steps.hear(event);
        if missed(event) && !self.stopping.get() {
            self.missed.borrow_mut().push(event.text.clone());
        }
        if let Some(part) = steps.part() {
            let bar = self.going.get_or_init(|| Share::below(&self.row));
            bar.draw(part);
        }
        match self.stopping.get() {
            true => String::new(),
            false => steps.doing(),
        }
    }

    pub fn missed(&self) -> String {
        self.missed.take().join("\n")
    }

    pub fn stop(&self) -> String {
        let words = t("Stopping", &[]);
        self.stopping.set(true);
        self.row.set(&words);
        words
    }

    pub fn end(&self, done: &Result<(), String>, press: &str) -> bool {
        self.going.get().iter().for_each(|bar| bar.hide());
        self.row.set(press);
        let mut steps = self.steps.take();
        steps.end(done);
        let urgent = gtk::AccessibleAnnouncementPriority::High;
        self.row.announce(&steps.outcome(done).1, urgent);
        steps.told
    }
}
