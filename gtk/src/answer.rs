use std::cell::OnceCell;

use settings_core::list::Item;
use solanum_common::look;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;

use crate::dialog::caption;
use crate::entry::shared;
use crate::find::classed;
use crate::share::Share;

pub struct Answer {
    row: look::Row,
    words: Option<gtk::Label>,
    share: OnceCell<Share>,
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
        }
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
}
