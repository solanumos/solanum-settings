use std::cell::RefCell;
use std::rc::Rc;

use settings_core::list::{Item, List};
use solanum_common::look;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::words::t;

use crate::burst::burst;
use crate::dialog::caption;
use crate::line::Line;

const APART: u32 = 32;
const LABELS: i32 = 96;
const GAP: i32 = 16;
const LINE: i32 = 24;
const WIDEST: i32 = 44;

pub struct Facts {
    pub line: Rc<Line>,
    table: gtk::Grid,
    told: RefCell<Vec<Item>>,
}

impl Facts {
    pub fn new(list: &List) -> Facts {
        let row = look::Row::note(&t(&list.label, &[]), "");
        row.add_css_class("facts");
        let table = gtk::Grid::builder()
            .column_spacing(GAP)
            .valign(gtk::Align::Center)
            .build();
        let beside = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .can_focus(false)
            .can_target(false)
            .halign(gtk::Align::Start)
            .column_spacing(APART)
            .row_spacing(GAP as u32)
            .max_children_per_line(2)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        beside.append(&burst());
        beside.append(&table);
        if let Some(column) = row.child().and_downcast::<gtk::Box>() {
            column
                .first_child()
                .iter()
                .for_each(|line| line.set_visible(false));
            column.append(&beside);
        }
        let words: Vec<&str> = list.keywords.iter().map(String::as_str).collect();
        let row = row.keywords(&words);
        Facts {
            line: Rc::new(Line::new(row, "")),
            table,
            told: RefCell::default(),
        }
    }

    pub fn show(&self, items: &[Item]) {
        if self.told.replace(items.to_vec()) == items {
            return;
        }
        while let Some(child) = self.table.first_child() {
            self.table.remove(&child);
        }
        for (at, item) in (0..).zip(items) {
            let (name, value) = (
                caption(&item.label, "heading"),
                caption(&item.value, "fact"),
            );
            name.set_size_request(LABELS, LINE);
            value.set_wrap(true);
            value.set_max_width_chars(WIDEST);
            self.table.attach(&name, 0, at, 1, 1);
            self.table.attach(&value, 1, at, 1, 1);
        }
        let said = |item: &Item| format!("{} {}", item.label, item.value);
        let said: Vec<String> = items.iter().map(said).collect();
        self.line.widget.set(&said.join(". "));
    }
}
