use settings_core::row::{Kind, Row, Whose};
use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::words::t;

pub struct Shown {
    pub row: Row,
    pub widget: look::Row,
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
        Kind::Button => look::Row::button(&label, &t("Open", &[])),
        Kind::Note => look::Row::note(&label, ""),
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
            .help(&t(&row.help, &[]))
            .whose(&whose)
            .keywords(&keywords)
            .on_change(changed);
        Shown {
            row: row.clone(),
            widget,
        }
    }

    pub fn read(&self, value: &Result<String, String>) {
        let editing = self.widget.focus_child().is_some();
        if let Ok(value) = value {
            if !editing && self.widget.value() != *value {
                self.widget.set(value);
            }
        }
    }
}
