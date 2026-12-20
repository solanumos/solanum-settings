use std::cell::{Cell, RefCell};

use settings_core::row::{Kind, Row, Whose};
use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;

pub struct Shown {
    pub row: Row,
    pub widget: look::Row,
    failed: RefCell<String>,
    unread: RefCell<String>,
    waiting: Cell<bool>,
}

fn widget(row: &Row) -> look::Row {
    let label = t(&row.label, &[]);
    let labels: Vec<String> = row
        .choices
        .iter()
        .map(|choice| t(&choice.label, &[]))
        .collect();
    let choices: Vec<(&str, &str)> = row
        .choices
        .iter()
        .zip(&labels)
        .map(|(choice, label)| (choice.value.as_str(), label.as_str()))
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
    pub fn new(row: &Row, changed: impl Fn(&str) + 'static) -> Shown {
        let keywords: Vec<&str> = row.keywords.iter().map(String::as_str).collect();
        let whose = match row.whose {
            Whose::Yours => String::new(),
            Whose::Computer => t("Everyone", &[]),
        };
        let widget = widget(row)
            .whose(&whose)
            .keywords(&keywords)
            .on_change(changed);
        let shown = Shown {
            row: row.clone(),
            widget,
            failed: RefCell::default(),
            unread: RefCell::default(),
            waiting: Cell::new(false),
        };
        shown.tell();
        shown
    }

    fn tell(&self) {
        let (failed, unread) = (self.failed.borrow(), self.unread.borrow());
        let help = t(&self.row.help, &[]);
        let said = [&failed, &unread, &help]
            .into_iter()
            .find(|text| !text.is_empty());
        self.widget.clone().help(said.unwrap_or(&help));
        self.widget.status(match self.waiting.get() {
            true => Some(Status::Running),
            false => (!failed.is_empty()).then_some(Status::Fail),
        });
        let focused = self.widget.has_focus() || self.widget.focus_child().is_some();
        self.widget.set_sensitive(unread.is_empty() || focused);
    }

    pub fn read(&self, value: &Result<String, String>) {
        let editing = self.widget.focus_child().is_some();
        if let Ok(value) = value {
            if !editing && self.widget.value() != *value {
                self.widget.set(value);
            }
        }
        let unread = value.as_ref().err().cloned().unwrap_or_default();
        if self.unread.replace(unread.clone()) != unread {
            self.tell();
        }
    }

    pub fn wait(&self) {
        self.waiting.set(true);
        self.tell();
    }

    pub fn end(&self, failed: &str) {
        let waited = self.waiting.replace(false);
        if self.failed.replace(failed.to_string()) != failed || waited {
            self.tell();
        }
    }
}
