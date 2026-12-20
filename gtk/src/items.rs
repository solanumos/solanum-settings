use std::cell::RefCell;
use std::rc::Rc;

use settings_core::list::{Action, Item, List};
use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;

use crate::find::{classed, labels, reveal_soon};
use crate::graph::Graph;
use crate::line::Line;
use crate::preview::Preview;

const SHORT: usize = 40;

pub type Press = Rc<dyn Fn(&str, bool)>;

struct Entry {
    item: Item,
    line: Rc<Line>,
    graph: Option<Graph>,
    preview: Option<Preview>,
}

pub struct Listed {
    pub list: List,
    page: look::Page,
    head: Rc<Line>,
    entries: RefCell<Vec<Entry>>,
    press: Press,
}

fn more(row: &look::Row, id: &str, press: &Press) {
    let button = gtk::Button::builder()
        .label(t("More", &[]))
        .focusable(false)
        .build();
    let (pressed, own) = (press.clone(), id.to_string());
    button.connect_clicked(move |_| pressed(&own, true));
    if let Some(control) = classed::<gtk::Box>(row, "control") {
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
    if let Some(detail) = classed::<gtk::Label>(&row, "detail") {
        detail.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
    }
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

fn tag(row: &look::Row, words: &str) {
    let long = words.chars().count() > SHORT;
    labels(row, &|label| {
        if label.has_css_class("word") {
            label.set_wrap(long);
        }
    });
    row.clone().whose(words);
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
            && self.item.picture.is_none() == item.picture.is_none()
    }

    fn show(&mut self, item: &Item) {
        self.line.describe(&item.detail);
        self.line.mark(item.mark);
        if item.actions.is_empty() {
            self.line.widget.set(&item.value);
        } else {
            tag(&self.line.widget, &item.value);
        }
        if let Some(graph) = &self.graph {
            graph.draw(&item.graph);
        }
        if let (Some(preview), Some(picture)) = (&self.preview, &item.picture) {
            preview.show(picture);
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
        let graph = (!item.graph.is_empty()).then(|| Graph::below(&widget));
        let preview = item.picture.as_ref().map(|_| Preview::beside(&widget));
        let mut entry = Entry {
            item: item.clone(),
            line: Rc::new(Line::new(widget, &item.detail)),
            graph,
            preview,
        };
        entry.show(item);
        entry
    }

    fn settle(&self, line: &Line, above: &look::Row) {
        let row = &line.widget;
        if above.next_sibling().as_ref() == Some(row.upcast_ref()) {
            return;
        }
        let focused = line.focused();
        self.page.remove(row);
        self.page.insert_after(row, above);
        if focused {
            row.grab_focus();
            reveal_soon(row);
        }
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
            tag(&self.head.widget, words);
        }
    }

    pub fn show(&self, read: &Result<Vec<Item>, String>) -> Vec<(Rc<Line>, Item)> {
        let items = read.as_deref().unwrap_or_default();
        let why = read.as_ref().err().map_or("", String::as_str);
        self.head.unread(why);
        let nothing = why.is_empty() && items.is_empty();
        self.head.widget.set_visible(!nothing || !self.list.hide);
        self.say(&if nothing {
            t(&self.list.empty, &[])
        } else {
            String::new()
        });
        let before = self.entries.take();
        let focused = before.iter().position(|entry| entry.line.focused());
        let fits = |entry: &Entry| {
            let item = items.iter().find(|item| item.id == entry.item.id);
            item.is_some_and(|item| entry.fits(item))
        };
        let (mut kept, stale): (Vec<Entry>, Vec<Entry>) = before.into_iter().partition(fits);
        let lost = focused.filter(|_| stale.iter().any(|entry| entry.line.focused()));
        let was = stale.iter().find(|entry| entry.line.focused());
        let was = was.map(|entry| entry.item.id.clone());
        let mut above = self.head.widget.clone();
        let mut made = Vec::new();
        for item in items {
            let same = |entry: &&mut Entry| entry.item.id == item.id;
            if let Some(entry) = kept.iter_mut().find(same) {
                entry.show(item);
                if self.list.every == 0 {
                    self.settle(&entry.line, &above);
                }
                above = entry.line.widget.clone();
                continue;
            }
            let entry = self.entry(item);
            self.page.insert_after(&entry.line.widget, &above);
            above = entry.line.widget.clone();
            made.push((entry.line.clone(), item.clone()));
            kept.push(entry);
        }
        self.entries.replace(kept);
        if let Some(at) = lost {
            let next = items.iter().find(|item| Some(&item.id) == was.as_ref());
            let next = next.or_else(|| items.get(at)).or(items.last());
            let line = next.and_then(|item| self.line(&item.id));
            let row = &line.as_ref().unwrap_or(&self.head).widget;
            row.grab_focus();
            reveal_soon(row);
        }
        for entry in stale {
            self.page.remove(&entry.line.widget);
        }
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
