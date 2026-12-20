use std::cell::RefCell;
use std::rc::Rc;

use settings_core::list::{Action, Item, List};
use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;

use crate::graph;
use crate::line::Line;

pub type Press = Rc<dyn Fn(&str, bool)>;

struct Entry {
    item: Item,
    line: Rc<Line>,
    graph: Option<graph::Graph>,
}

pub struct Listed {
    pub list: List,
    page: look::Page,
    head: Rc<Line>,
    entries: RefCell<Vec<Entry>>,
    press: Press,
}

fn control(widget: &gtk::Widget) -> Option<gtk::Box> {
    let found = widget.downcast_ref::<gtk::Box>();
    if let Some(found) = found.filter(|found| found.has_css_class("control")) {
        return Some(found.clone());
    }
    std::iter::successors(widget.first_child(), |child| child.next_sibling())
        .find_map(|child| control(&child))
}

fn more(row: &look::Row, id: &str, press: &Press) {
    let button = gtk::Button::builder()
        .label(t("More", &[]))
        .focusable(false)
        .build();
    let (pressed, own) = (press.clone(), id.to_string());
    button.connect_clicked(move |_| pressed(&own, true));
    if let Some(control) = control(row.upcast_ref()) {
        control.append(&button);
    }
    let keys = gtk::EventControllerKey::new();
    let (pressed, own) = (press.clone(), id.to_string());
    keys.connect_key_pressed(move |_, key, _, _| {
        let asked = key == gdk::Key::space;
        if asked {
            pressed(&own, true);
        }
        glib::Propagation::from(asked)
    });
    row.add_controller(keys);
}

fn widget(list: &List, id: &str, label: &str, actions: &[Action], press: &Press) -> look::Row {
    let row = match actions.first() {
        Some(action) => look::Row::button(label, &action.label),
        None => look::Row::note(label, ""),
    };
    let own = t(&list.label, &[]);
    let words = list.keywords.iter().map(String::as_str);
    let words: Vec<&str> = words.chain([own.as_str()]).collect();
    let (pressed, own) = (press.clone(), id.to_string());
    let row = row
        .keywords(&words)
        .on_change(move |_| pressed(&own, false));
    if actions.len() > 1 {
        more(&row, id, press);
    }
    row
}

impl Entry {
    fn fits(&self, item: &Item) -> bool {
        let names = |item: &Item| -> Vec<(String, String)> {
            let pair = |action: &Action| (action.name.clone(), action.label.clone());
            item.actions.iter().map(pair).collect()
        };
        self.item.label == item.label
            && names(&self.item) == names(item)
            && self.item.graph.is_empty() == item.graph.is_empty()
    }

    fn show(&mut self, item: &Item) {
        self.line.describe(&item.detail);
        self.line.mark(item.mark);
        if item.actions.is_empty() {
            self.line.widget.set(&item.value);
        } else {
            self.line.widget.clone().whose(&item.value);
        }
        if let Some(graph) = &self.graph {
            graph.draw(&item.graph);
        }
        self.item = item.clone();
    }
}

impl Listed {
    pub fn new(list: &List, page: &look::Page, press: Press) -> Listed {
        let whole = list.whole();
        let label = t(&list.label, &[]);
        let head = widget(list, "", &label, &whole, &press);
        page.add(&head);
        Listed {
            list: list.clone(),
            page: page.clone(),
            head: Rc::new(Line::new(head, &t(&list.help, &[]))),
            entries: RefCell::default(),
            press,
        }
    }

    pub fn head(&self) -> &Rc<Line> {
        &self.head
    }

    pub fn line(&self, id: &str) -> Option<Rc<Line>> {
        if id.is_empty() {
            return Some(self.head.clone());
        }
        let entries = self.entries.borrow();
        let entry = entries.iter().find(|entry| entry.item.id == id)?;
        Some(entry.line.clone())
    }

    pub fn item(&self, id: &str) -> Option<Item> {
        if id.is_empty() {
            let mut item = Item::new("", &t(&self.list.label, &[]));
            item.actions = self.list.whole();
            return Some(item);
        }
        let entries = self.entries.borrow();
        let entry = entries.iter().find(|entry| entry.item.id == id)?;
        Some(entry.item.clone())
    }

    fn entry(&self, item: &Item) -> Entry {
        let widget = widget(
            &self.list,
            &item.id,
            &item.label,
            &item.actions,
            &self.press,
        );
        let graph = (!item.graph.is_empty()).then(|| graph::Graph::below(&widget));
        let mut entry = Entry {
            item: item.clone(),
            line: Rc::new(Line::new(widget, &item.detail)),
            graph,
        };
        entry.show(item);
        entry
    }

    fn say(&self, words: &str) {
        if self
            .head
            .widget
            .css_classes()
            .iter()
            .any(|class| class == "note")
        {
            self.head.widget.set(words);
        } else {
            self.head.widget.clone().whose(words);
        }
    }

    pub fn show(&self, read: &Result<Vec<Item>, String>) -> Vec<(Rc<Line>, Item)> {
        let items = read.as_deref().unwrap_or_default();
        let why = read.as_ref().err().map_or("", String::as_str);
        self.head.unread(why);
        let nothing = why.is_empty() && items.is_empty();
        self.say(&if nothing {
            t(&self.list.empty, &[])
        } else {
            String::new()
        });
        let mut kept = Vec::new();
        let mut focused = None;
        for entry in self.entries.take() {
            let item = items.iter().find(|item| item.id == entry.item.id);
            if item.is_some_and(|item| entry.fits(item)) {
                kept.push(entry);
                continue;
            }
            if entry.line.focused() && item.is_some() {
                focused = Some(entry.item.id.clone());
            }
            self.page.remove(&entry.line.widget);
        }
        let mut before = self.head.widget.clone();
        let mut made = Vec::new();
        for item in items {
            let same = |entry: &&mut Entry| entry.item.id == item.id;
            if let Some(entry) = kept.iter_mut().find(same) {
                entry.show(item);
                before = entry.line.widget.clone();
                continue;
            }
            let entry = self.entry(item);
            self.page.insert_after(&entry.line.widget, &before);
            if focused.as_ref() == Some(&item.id) {
                entry.line.widget.grab_focus();
            }
            before = entry.line.widget.clone();
            made.push((entry.line.clone(), item.clone()));
            kept.push(entry);
        }
        self.entries.replace(kept);
        made
    }

    pub fn calm(&self, busy: impl Fn(&str) -> bool) {
        if !busy("") {
            self.head.end("");
        }
        for entry in self.entries.borrow().iter() {
            if !busy(&entry.item.id) {
                entry.line.end("");
            }
        }
    }
}
