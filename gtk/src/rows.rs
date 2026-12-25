use std::rc::Rc;

use settings_core::row::{Choice, Kind, Row, Whose};
use solanum_common::look;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::find::{classed, search_in_many};
use crate::line::Line;
use crate::strip;

pub struct Shown {
    pub row: Row,
    pub line: Rc<Line>,
}

fn pairs(choices: &[Choice]) -> Vec<(String, String)> {
    choices
        .iter()
        .map(|choice| (choice.value.clone(), t(&choice.label, &[])))
        .collect()
}

fn widget(row: &Row) -> look::Row {
    let label = t(&row.label, &[]);
    let pairs = pairs(&row.choices);
    let choices: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(value, label)| (value.as_str(), label.as_str()))
        .collect();
    let [min, max, step] = [row.min, row.max, row.step].map(Option::unwrap_or_default);
    match row.kind {
        Kind::Toggle => look::Row::toggle(&label, false),
        Kind::Choice => look::Row::choice(&label, &choices, ""),
        Kind::Slider => look::Row::slider(&label, min, max, step, min).unit(&t(&row.unit, &[])),
        Kind::Time => look::Row::time(&label, ""),
        Kind::Text => look::Row::text(&label, ""),
        Kind::Button if row.press.is_empty() => look::Row::button(&label, &t("Open", &[])),
        Kind::Button => look::Row::button(&label, &t(&row.press, &[])),
        Kind::Note => look::Row::note(&label, ""),
        Kind::Arrange => {
            let lines: Vec<String> = row.lines.iter().map(|line| t(line, &[])).collect();
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            look::Row::arrange(&label, &lines, &choices, "")
        }
    }
}

impl Shown {
    pub fn new(row: &Row, shared: bool, changed: impl Fn(&str) + 'static) -> Shown {
        let keywords: Vec<&str> = row.keywords.iter().map(String::as_str).collect();
        let whose = match row.whose {
            Whose::Computer if !shared => t("All users", &[]),
            _ => String::new(),
        };
        let widget = widget(row);
        match row.kind {
            Kind::Arrange => strip::contain(&widget),
            Kind::Choice => search_in_many(&widget, row.choices.len()),
            _ => {}
        }
        let widget = widget.whose(&whose).keywords(&keywords).on_change(changed);
        Shown {
            line: Rc::new(Line::new(widget, &t(&row.help, &[]))),
            row: row.clone(),
        }
    }

    pub fn read(&self, value: &Result<String, String>) {
        let widget = &self.line.widget;
        let editing = widget.focus_child().is_some();
        if let Ok(value) = value {
            if !editing && widget.value() != *value {
                widget.set(value);
            }
            if self.row.same.is_empty() {
                let warned = self.row.warn.as_ref() == Some(value);
                self.line.mark(warned.then_some(Status::Warn));
            }
        }
        let shown = value.is_ok() || self.line.focused();
        widget.set_sensitive(shown);
        if let Some(control) = classed::<gtk::Box>(widget, "control") {
            control.set_visible(shown);
            control.set_opacity(if value.is_ok() { 1.0 } else { 0.0 });
        }
    }

    pub fn clash(&self, means: Option<String>) {
        if !self.row.same.is_empty() {
            self.line.mark(means.is_some().then_some(Status::Warn));
            let help = || t(&self.row.help, &[]);
            self.line.describe(&means.unwrap_or_else(help));
        }
    }

    pub fn unread(&self, why: &str) {
        self.line.unread(&self.row.unread(why));
    }

    pub fn same(&self, choices: &[Choice]) -> bool {
        pairs(&self.row.choices) == pairs(choices)
    }

    pub fn offer(&self, choices: &[Choice]) {
        let pairs = pairs(choices);
        let choices: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(value, label)| (value.as_str(), label.as_str()))
            .collect();
        self.line.widget.choices(&choices);
        search_in_many(&self.line.widget, choices.len());
    }
}
