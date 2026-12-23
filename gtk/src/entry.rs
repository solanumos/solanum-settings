use settings_core::job::Key;
use settings_core::list::{Action, Control, Item, List, WHOLE};
use settings_core::row::Kind;
use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;
use std::rc::Rc;

use crate::find::{classed, labels, search_in_many};
use crate::graph::Graph;
use crate::line::Line;
use crate::print::Print;
use crate::share::Share;

const SHORT: usize = 40;
const SIDE: i32 = 40;

pub enum How<'a> {
    First,
    More,
    Remove,
    Value(&'a str),
    Close,
}

pub type Press = Rc<dyn Fn(&Key, How)>;

pub struct Entry {
    pub key: Key,
    pub item: Item,
    pub line: Rc<Line>,
    pub open: bool,
    pub inside: Vec<Entry>,
    acts: bool,
    graph: Option<Graph>,
    share: Option<Share>,
    print: Option<Print>,
}

fn more(row: &look::Row, key: &Key, press: &Press) {
    let button = gtk::Button::builder()
        .label(t("More", &[]))
        .focusable(false)
        .build();
    let (pressed, own) = (press.clone(), key.clone());
    button.connect_clicked(move |_| pressed(&own, How::More));
    if let Some(control) = classed::<gtk::Box>(row, "control") {
        control.append(&button);
    }
}

fn more_on_space(row: &look::Row, key: &Key, press: &Press) {
    let keys = gtk::EventControllerKey::new();
    let (pressed, own) = (press.clone(), key.clone());
    keys.connect_key_pressed(move |_, key, _, _| {
        let asked = key == gdk::Key::space;
        if asked {
            pressed(&own, How::More);
        }
        glib::Propagation::from(asked)
    });
    row.add_controller(keys);
}

pub fn has_more(item: &Item) -> bool {
    item.actions.len() > 1 || !item.whole.is_empty()
}

fn away(item: &Item) -> bool {
    let first = item.actions.first();
    item.actions.len() == 1 && first.is_some_and(|action| action.goes.is_some())
}

fn arrow(row: &look::Row) {
    let arrow = gtk::Image::from_icon_name("pan-end-symbolic");
    arrow.add_css_class("arrow");
    if let Some(control) = classed::<gtk::Box>(row, "control") {
        control.append(&arrow);
    }
}

fn print(row: &look::Row) -> Print {
    let print = Print::new(SIDE, SIDE);
    print.widget.set_valign(gtk::Align::Center);
    let line = row.child().and_then(|column| column.first_child());
    if let Some(line) = line.and_downcast::<gtk::Box>() {
        line.prepend(&print.widget);
    }
    print
}

fn controlled(label: &str, control: &Control) -> look::Row {
    let choices: Vec<(&str, &str)> = control
        .choices
        .iter()
        .map(|(value, label)| (value.as_str(), label.as_str()))
        .collect();
    match control.kind {
        Kind::Toggle => look::Row::toggle(label, false),
        Kind::Choice => {
            let row = look::Row::choice(label, &choices, "");
            search_in_many(&row, choices.len());
            row
        }
        _ => look::Row::text(label, ""),
    }
}

pub fn widget(list: &List, item: &Item, key: &Key, press: &Press) -> look::Row {
    let row = match (&item.control, item.actions.first()) {
        (Some(control), _) => controlled(&item.label, control),
        (None, Some(_)) if away(item) => look::Row::button(&item.label, ""),
        (None, Some(action)) => look::Row::button(&item.label, &action.label),
        (None, None) => look::Row::note(&item.label, ""),
    };
    labels(&row, &|label| {
        if label.has_css_class("detail") || label.has_css_class("label") {
            label.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
        }
    });
    let own = t(&list.label, &[]);
    let words = list.keywords.iter().map(String::as_str);
    let words: Vec<&str> = words.chain([own.as_str(), &item.keywords]).collect();
    let valued = item.control.is_some();
    let (pressed, own) = (press.clone(), key.clone());
    let row = row.keywords(&words).on_change(move |value| {
        let how = if valued {
            How::Value(value)
        } else {
            How::First
        };
        pressed(&own, how);
    });
    if item.actions.len() > 1 {
        more(&row, key, press);
    }
    if has_more(item) {
        more_on_space(&row, key, press);
    }
    if away(item) {
        arrow(&row);
    }
    row
}

pub fn shared(part: u16) -> f64 {
    f64::from(part) / f64::from(WHOLE)
}

fn tag(row: &look::Row, words: &str) {
    let long = words.chars().count() > SHORT;
    labels(row, &|label| {
        if label.has_css_class("word") {
            label.set_wrap(long);
        }
    });
    row.clone().tag(words);
}

pub fn last(row: &look::Row) -> look::Row {
    let run = |row: &look::Row| {
        let next = row.next_sibling().and_downcast::<look::Row>();
        next.filter(|next| next.has_css_class("run"))
    };
    let runs = std::iter::successors(Some(row.clone()), run);
    runs.last().unwrap_or_else(|| row.clone())
}

impl Entry {
    pub fn new(list: &List, item: &Item, key: Key, press: &Press) -> Entry {
        let widget = widget(list, item, &key, press);
        let acts = item.control.is_none() && !item.actions.is_empty();
        let graph = (!item.graph.is_empty()).then(|| Graph::below(&widget));
        let share = item.share.map(|_| Share::below(&widget));
        let print = item.picture.as_ref().map(|_| print(&widget));
        let mut entry = Entry {
            key,
            item: item.clone(),
            line: Rc::new(Line::new(widget, &item.detail)),
            open: false,
            inside: Vec::new(),
            acts,
            graph,
            share,
            print,
        };
        entry.show(item, false);
        entry
    }

    pub fn fits(&self, item: &Item) -> bool {
        let names = |item: &Item| -> Vec<String> {
            let name = |action: &Action| action.name.clone();
            item.actions.iter().map(name).collect()
        };
        self.item.label == item.label
            && self.item.control == item.control
            && names(&self.item) == names(item)
            && has_more(&self.item) == has_more(item)
            && self.item.graph.is_empty() == item.graph.is_empty()
            && self.item.share.is_none() == item.share.is_none()
            && self.item.picture.is_none() == item.picture.is_none()
    }

    fn hold(&self, value: &str, busy: bool) {
        let widget = &self.line.widget;
        let editing = widget.focus_child().is_some();
        if !busy && !editing && widget.value() != value {
            widget.set(value);
        }
    }

    pub fn show(&mut self, item: &Item, busy: bool) {
        self.item = item.clone();
        self.line.describe(&item.detail);
        let whole = Some(item.whole.as_str()).filter(|whole| !whole.is_empty());
        self.line.widget.set_tooltip_text(whole);
        self.line.mark(item.mark);
        if item.control.is_some() {
            self.hold(&item.value, busy);
        } else {
            let (now, value) = match item.now {
                true => (item.value.as_str(), ""),
                false => ("", item.value.as_str()),
            };
            tag(&self.line.widget, now);
            if self.acts {
                self.line.widget.beside(value);
                self.word();
            } else {
                self.line.widget.set(value);
            }
        }
        if let Some(graph) = &self.graph {
            graph.draw(&item.graph);
        }
        if let (Some(share), Some(part)) = (&self.share, item.share) {
            share.draw(shared(part));
        }
        if let (Some(print), Some(picture)) = (&self.print, &item.picture) {
            print.show(picture);
        }
    }

    pub fn word(&self) {
        let actions = self.dressed().actions;
        if let Some(first) = actions.first().filter(|_| !away(&self.item)) {
            self.line.widget.set(&first.label);
        }
    }

    pub fn dressed(&self) -> Item {
        let mut item = self.item.clone();
        for action in item.actions.iter_mut().filter(|action| action.inside) {
            if self.open {
                action.label = t("Close", &[]);
            }
        }
        item
    }

    pub fn opens(&self) -> bool {
        self.item.actions.iter().any(|action| action.inside)
    }

    pub fn last(&self) -> look::Row {
        let under = self.inside.last().map(Entry::last);
        under.unwrap_or_else(|| last(&self.line.widget))
    }

    pub fn rows(&self) -> Vec<look::Row> {
        let end = self.last();
        let next = |row: &look::Row| {
            let next = row.next_sibling().and_downcast::<look::Row>();
            next.filter(|_| *row != end)
        };
        std::iter::successors(Some(self.line.widget.clone()), next).collect()
    }

    pub fn remove(&self, page: &look::Page) {
        for entry in &self.inside {
            entry.remove(page);
        }
        page.remove(&self.line.widget);
    }

    pub fn find(&self, key: &Key) -> Option<&Entry> {
        if self.key == *key {
            return Some(self);
        }
        self.inside.iter().find(|entry| entry.key == *key)
    }
}
