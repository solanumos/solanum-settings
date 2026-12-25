use std::cell::{Cell, RefCell};
use std::rc::Rc;

use settings_core::steps::{SHOWN, Steps};
use solanum_common::events::Event;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::look::{self, Mark};
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::find::{classed, reveal_end};
use crate::line::Line;

const FRAMES: u8 = 2;

pub struct Run {
    pub line: Line,
    below: gtk::Box,
    list: gtk::Box,
    bar: gtk::ProgressBar,
    said: gtk::Label,
    output: gtk::Box,
    words: gtk::Label,
    last: gtk::Label,
    steps: RefCell<Steps>,
    running: Cell<bool>,
    stopping: Cell<bool>,
    frames: Rc<Cell<u8>>,
}

fn caption(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label
}

fn step(status: Option<Status>, text: &str) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    if let Some(status) = status {
        let mark = Mark::new(status);
        mark.widget().set_valign(gtk::Align::Start);
        line.append(mark.widget());
    }
    let class = if status.is_some() { "step" } else { "heading" };
    let words = caption(text, class);
    words.set_hexpand(true);
    line.append(&words);
    line
}

impl Run {
    pub fn new(label: &str, pressed: impl Fn() + 'static) -> Run {
        let row = look::Row::button(label, &t("Stop", &[])).on_change(move |_| pressed());
        row.add_css_class("run");
        let below = gtk::Box::new(gtk::Orientation::Vertical, 8);
        below.set_visible(false);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let bar = gtk::ProgressBar::builder().visible(false).build();
        bar.update_property(&[gtk::accessible::Property::Label(label)]);
        let said = caption("", "step");
        said.set_visible(false);
        let (words, last) = (caption("", "code"), caption("", "code"));
        words.add_css_class("soft");
        let output = gtk::Box::new(gtk::Orientation::Vertical, 0);
        output.set_visible(false);
        output.append(&words);
        output.append(&last);
        below.append(&list);
        below.append(&said);
        below.append(&output);
        if let Some(column) = row.child().and_downcast::<gtk::Box>() {
            column.append(&bar);
            column.append(&below);
        }
        if let Some(mark) = classed::<gtk::Box>(&row, "mark") {
            let title = mark.parent().and_downcast::<gtk::Box>();
            title
                .iter()
                .for_each(|title| title.reorder_child_after(&mark, gtk::Widget::NONE));
        }
        let line = Line::new(row, &t("Starting", &[]));
        line.wait("");
        Run {
            line,
            below,
            list,
            bar,
            said,
            output,
            words,
            last,
            steps: RefCell::default(),
            running: Cell::new(true),
            stopping: Cell::new(false),
            frames: Rc::default(),
        }
    }

    pub fn on_escape(&self, left: impl Fn() -> bool + 'static) {
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            glib::Propagation::from(key == gdk::Key::Escape && left())
        });
        self.line.widget.add_controller(keys);
    }

    pub fn running(&self) -> bool {
        self.running.get()
    }

    fn draw(&self, now: &str) {
        let steps = self.steps.borrow();
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        let shown = steps.earlier(now);
        let skipped = shown.len().saturating_sub(SHOWN);
        for (status, text) in &shown[skipped..] {
            self.list.append(&step(*status, text));
        }
        self.bar.set_visible(steps.part().is_some());
        self.bar.set_fraction(steps.part().unwrap_or_default());
        self.said.set_text(&steps.said.join("\n"));
        self.said.set_visible(!steps.said.is_empty());
        let mut lines: Vec<&str> = steps.lines.iter().map(String::as_str).collect();
        let last = lines.pop();
        self.words.set_text(&lines.join("\n"));
        self.words.set_visible(!lines.is_empty());
        self.last.set_text(last.unwrap_or_default());
        self.output.set_visible(last.is_some());
        let empty = shown.is_empty() && steps.said.is_empty() && last.is_none();
        self.below.set_visible(!empty);
        self.follow();
    }

    fn follow(&self) {
        let row = &self.line.widget;
        if !row.has_focus() || self.frames.replace(FRAMES) > 0 {
            return;
        }
        let frames = self.frames.clone();
        row.add_tick_callback(move |row, _| {
            reveal_end(row);
            let left = frames.get() - 1;
            frames.set(left);
            glib::ControlFlow::from(left > 0)
        });
    }

    pub fn hear(&self, event: &Event) {
        self.steps.borrow_mut().hear(event);
        let doing = self.steps.borrow().doing();
        if !self.stopping.get() {
            self.line.wait(&doing);
        }
        self.draw(&doing);
    }

    pub fn end(&self, done: &Result<(), String>) {
        self.running.set(false);
        self.steps.borrow_mut().end(done);
        self.line.widget.set(&t("Close", &[]));
        let (status, words) = self.steps.borrow().outcome(done);
        self.line.describe(&words);
        self.line.mark(Some(status));
        self.line.end("");
        self.draw(&words);
        let urgent = gtk::AccessibleAnnouncementPriority::High;
        self.line.widget.announce(&words, urgent);
    }

    pub fn stopping(&self) {
        let words = t("Stopping", &[]);
        self.line.widget.set(&words);
        self.line.wait(&words);
        self.stopping.set(true);
    }
}
