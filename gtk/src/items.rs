use std::cell::{Cell, RefCell};
use std::rc::Rc;

use settings_core::job::Key;
use settings_core::list::{Item, List, Look};
use solanum_common::events::Event;
use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::answer::Answer;
use crate::entry::{Entry, How, Press, last, widget};
use crate::facts::Facts;
use crate::find::focus;
use crate::line::Line;
use crate::tiles::{Tile, Tiles};

pub type Made = Vec<(gtk::Widget, Item)>;

pub struct Listed {
    pub list: List,
    pub tiles: Option<Tiles>,
    facts: Option<Facts>,
    answer: Option<Answer>,
    page: look::Page,
    head: Rc<Line>,
    entries: RefCell<Vec<Entry>>,
    told: Cell<bool>,
    fits: Cell<bool>,
    kept: RefCell<Result<Vec<Item>, String>>,
    bare: Cell<bool>,
    press: Press,
}

struct Place<'a> {
    list: &'a List,
    page: &'a look::Page,
    press: &'a Press,
    busy: &'a dyn Fn(&Key) -> bool,
    under: Option<&'a str>,
}

fn close_on_escape(row: &look::Row, key: Key, press: &Press) {
    let keys = gtk::EventControllerKey::new();
    let press = press.clone();
    keys.connect_key_pressed(move |_, pressed, _, _| {
        let left = pressed == gdk::Key::Escape;
        if left {
            press(&key, How::Close);
        }
        glib::Propagation::from(left)
    });
    row.add_controller(keys);
}

impl Place<'_> {
    fn entry(&self, item: &Item) -> Entry {
        let (list, id) = (self.list.name.clone(), item.id.clone());
        let Some(under) = self.under.map(str::to_string) else {
            return Entry::new(self.list, item, Key::Item(list, id), self.press);
        };
        let outer = Key::Item(list.clone(), under.clone());
        let entry = Entry::new(self.list, item, Key::Inside(list, under, id), self.press);
        entry.line.widget.add_css_class("inside");
        close_on_escape(&entry.line.widget, outer, self.press);
        entry
    }

    fn settle(&self, entry: &Entry, above: &look::Row) {
        let row = &entry.line.widget;
        let moves = self.under.is_some() || self.list.every == 0;
        if !moves || above.next_sibling().as_ref() == Some(row.upcast_ref()) {
            return;
        }
        let mut above = above.clone();
        for row in entry.rows() {
            let focused = row.is_focus() || row.focus_child().is_some();
            self.page.remove(&row);
            self.page.insert_after(&row, &above);
            if focused {
                focus(&row);
            }
            above = row;
        }
    }

    fn add(&self, item: &Item, stale: &mut Vec<Entry>, above: &look::Row) -> Entry {
        let mut entry = self.entry(item);
        let old = stale.iter().position(|old| old.item.id == item.id);
        let Some(mut old) = old.map(|at| stale.remove(at)) else {
            self.page.insert_after(&entry.line.widget, above);
            return entry;
        };
        self.page.insert_after(&entry.line.widget, &old.line.widget);
        if old.open && entry.item.opens() {
            entry.open = true;
            entry.inside = std::mem::take(&mut old.inside);
            entry.word();
        }
        old.remove(self.page);
        self.settle(&entry, above);
        entry
    }

    fn arrange(&self, before: Vec<Entry>, items: &[Item], above: &look::Row) -> (Vec<Entry>, Made) {
        let focused = before.iter().position(|entry| entry.line.focused());
        let now = |entry: &Entry| items.iter().find(|item| item.id == entry.item.id);
        let fits = |entry: &Entry| now(entry).is_some_and(|item| entry.fits(item));
        let (mut entries, stale): (Vec<Entry>, Vec<Entry>) = before.into_iter().partition(fits);
        let was = stale.iter().find(|entry| entry.line.focused());
        let was = was.map(|entry| entry.item.id.clone());
        let (mut stale, gone): (Vec<Entry>, Vec<Entry>) =
            stale.into_iter().partition(|entry| now(entry).is_some());
        gone.iter().for_each(|entry| entry.remove(self.page));
        let mut made = Vec::new();
        let mut below = last(above);
        for item in items {
            let same = |entry: &&mut Entry| entry.item.id == item.id;
            if let Some(entry) = entries.iter_mut().find(same) {
                entry.show(item, (self.busy)(&entry.key));
                self.settle(entry, &below);
                below = entry.last();
                continue;
            }
            let entry = self.add(item, &mut stale, &below);
            below = entry.last();
            made.push((entry.line.widget.clone().upcast(), entry.dressed()));
            entries.push(entry);
        }
        entries.sort_by_key(|entry| items.iter().position(|item| item.id == entry.item.id));
        if let (Some(at), Some(was)) = (focused, was) {
            let next = entries.iter().find(|entry| entry.item.id == was);
            let next = next.or_else(|| entries.get(at)).or(entries.last());
            focus(next.map_or(above, |entry| &entry.line.widget));
        }
        (entries, made)
    }
}

impl Listed {
    pub fn new(list: &List, page: &look::Page, over: &str, press: Press) -> Listed {
        let key = Key::Item(list.name.clone(), String::new());
        let head = widget(list, &list.head(), &key, &press);
        let answer = (list.look == Look::Answer).then(|| Answer::on(&head, &t(over, &[])));
        if let Some(answer) = &answer {
            answer.wait(&match list.own {
                true => String::new(),
                false => list.looks(),
            });
            answer.offer(list.own);
        }
        match list.look {
            Look::Row => page.add(&head),
            Look::Facts => {}
            Look::Answer => page.heading(look::Heading::from(&head).large()),
            _ => page.heading(&head),
        }
        answer.iter().for_each(Answer::placed);
        head.set_visible(!list.hide && list.look != Look::Facts);
        page.lines(matches!(list.look, Look::Rows | Look::Answer) && !list.plain);
        let late = answer.is_some() && !list.own;
        page.marks(late);
        let tiles = (list.look == Look::Tiles).then(|| Tiles::new(list, &press));
        let facts = (list.look == Look::Facts).then(|| Facts::new(list));
        tiles
            .iter()
            .for_each(|tiles| page.insert_after(&tiles.line.widget, &head));
        facts.iter().for_each(|facts| page.add(&facts.line.widget));
        let help = t(&list.help, &[]);
        let first = help.split(". ").next().filter(|_| late);
        let says = first.unwrap_or(&help);
        let head = match list.look {
            Look::Row => Line::new(head, says),
            _ => Line::head(head, says),
        };
        head.mark(late.then_some(Status::Running));
        Listed {
            list: list.clone(),
            tiles,
            facts,
            answer,
            page: page.clone(),
            head: Rc::new(head),
            entries: RefCell::default(),
            told: Cell::new(false),
            fits: Cell::new(true),
            kept: RefCell::new(Ok(Vec::new())),
            bare: Cell::new(true),
            press,
        }
    }

    pub fn told(&self) -> bool {
        self.facts.is_some() || self.told.get()
    }

    pub fn looks(&self) {
        if !self.told() && self.answer.is_none() {
            self.head.look(&self.list.looks());
        }
    }

    pub fn fit(&self, fits: bool) -> Option<Result<Vec<Item>, String>> {
        if self.fits.replace(fits) == fits {
            return None;
        }
        self.head.widget.set_visible(fits && !self.list.hide);
        self.told().then(|| self.kept.borrow().clone())
    }

    pub fn leads(&self) -> bool {
        self.list.leads(&self.kept.borrow())
    }

    pub fn head(&self) -> &Rc<Line> {
        &self.head
    }

    pub fn answers(&self) -> bool {
        self.answer.is_some()
    }

    pub fn begin(&self) {
        self.answer.iter().for_each(Answer::begin);
        self.head.wait("");
    }

    pub fn hear(&self, event: &Event) {
        let words = self.answer.as_ref().map(|answer| answer.hear(event));
        if let Some(words) = words.filter(|words| !words.is_empty()) {
            self.head.wait(&words);
        }
    }

    pub fn stop(&self) {
        let words = self.answer.as_ref().map(Answer::stop);
        self.head.wait(&words.unwrap_or_default());
    }

    pub fn missed(&self) -> String {
        self.answer.as_ref().map(Answer::missed).unwrap_or_default()
    }

    pub fn end(&self, done: &Result<(), String>) -> bool {
        let press = self.list.beside().into_iter().next();
        let press = press.map_or(String::new(), |action| action.label);
        let answer = self.answer.as_ref();
        answer.is_some_and(|answer| answer.end(done, &press))
    }

    fn with<R>(&self, key: &Key, work: impl FnOnce(&Entry) -> R) -> Option<R> {
        let entries = self.entries.borrow();
        let found = entries.iter().find_map(|entry| entry.find(key));
        found.map(work)
    }

    fn whole(&self, key: &Key) -> bool {
        matches!(key, Key::Item(_, id) if id.is_empty())
    }

    pub fn tile(&self, key: &Key) -> Option<Rc<Tile>> {
        self.tiles.as_ref().and_then(|tiles| tiles.tile(key))
    }

    pub fn line(&self, key: &Key) -> Option<Rc<Line>> {
        if self.whole(key) {
            return Some(self.head.clone());
        }
        match &self.tiles {
            Some(tiles) => Some(tiles.line.clone()),
            None => self.with(key, |entry| entry.line.clone()),
        }
    }

    pub fn item(&self, key: &Key) -> Option<Item> {
        if self.whole(key) {
            return Some(self.list.head());
        }
        if let Some(tile) = self.tile(key) {
            return Some(tile.item.clone());
        }
        self.with(key, Entry::dressed)
    }

    fn place<'a>(&'a self, under: Option<&'a str>, busy: &'a dyn Fn(&Key) -> bool) -> Place<'a> {
        Place {
            list: &self.list,
            page: &self.page,
            press: &self.press,
            busy,
            under,
        }
    }

    pub fn land(&self) -> bool {
        if let Some(facts) = &self.facts {
            return facts.line.widget.grab_focus();
        }
        if let Some(tiles) = &self.tiles {
            return tiles.enter(1);
        }
        let entries = self.entries.borrow();
        let first = entries.first();
        first.is_some_and(|entry| entry.line.widget.grab_focus())
    }

    pub fn arrive(&self) -> bool {
        if let Some(tiles) = self.tiles.as_ref().filter(|tiles| !tiles.bare()) {
            return tiles.focused() || tiles.enter(1);
        }
        let entries = self.entries.borrow();
        let answers = self.answers();
        let mut wanted = entries
            .iter()
            .filter(|entry| !answers || entry.item.mark.is_some());
        let acting = wanted.find(|entry| entry.line.widget.is_activatable());
        let row = acting.map_or(&self.head.widget, |entry| &entry.line.widget);
        row.is_mapped() && row.is_focusable() && (row.is_focus() || row.grab_focus())
    }

    pub fn show(&self, read: &Result<Vec<Item>, String>, busy: &dyn Fn(&Key) -> bool) -> Made {
        self.told.set(true);
        *self.kept.borrow_mut() = read.clone();
        let fits = self.fits.get();
        let found = read.as_deref().ok().filter(|_| fits);
        let (first, items) = self.list.shown(found.unwrap_or_default());
        if let Some(facts) = &self.facts {
            facts.show(items);
            return Vec::new();
        }
        self.head.widget.set_visible(fits && self.list.heads(read));
        self.head.look("");
        self.head.describe(&self.list.says(read));
        self.answer.iter().for_each(|answer| answer.offer(true));
        let bare = first.is_none() && items.is_empty();
        if !self.head.widget.is_activatable() && self.bare.replace(bare) != bare {
            let words = self.list.keywords.iter().filter(|_| bare);
            let words: Vec<&str> = words.map(String::as_str).collect();
            self.head.widget.clone().keywords(&words);
            self.head.widget.changed();
        }
        if let Some(answer) = &self.answer {
            self.head.mark(first.and_then(|first| first.mark));
            match first {
                Some(first) => {
                    self.head.describe(&first.detail);
                    answer.tell(first);
                }
                None => answer.wait(&t(&self.list.label, &[])),
            }
        }
        if let Some(tiles) = &self.tiles {
            let made = tiles.show(items, busy).into_iter();
            let told = made.map(|tile| (tile.button.clone().upcast(), tile.item.clone()));
            return told.collect();
        }
        let before = self.entries.take();
        let place = self.place(None, busy);
        let (entries, made) = place.arrange(before, items, &self.head.widget);
        self.entries.replace(entries);
        made
    }

    pub fn show_inside(
        &self,
        id: &str,
        read: &Result<Vec<Item>, String>,
        busy: &dyn Fn(&Key) -> bool,
    ) -> Made {
        let mut entries = self.entries.take();
        let mut made = Made::new();
        let same = |entry: &&mut Entry| entry.open && entry.item.id == id;
        if let Some(entry) = entries.iter_mut().find(same) {
            entry
                .line
                .unread(read.as_ref().err().map_or("", String::as_str));
            if let Ok(items) = read {
                let first = entry.inside.is_empty() && entry.line.focused();
                let before = std::mem::take(&mut entry.inside);
                let place = self.place(Some(id), busy);
                (entry.inside, made) = place.arrange(before, items, &entry.line.widget);
                if let Some(inner) = entry.inside.first().filter(|_| first) {
                    focus(&inner.line.widget);
                }
            }
        }
        self.entries.replace(entries);
        made
    }

    pub fn turn(&self, id: &str, open: bool) {
        let mut entries = self.entries.take();
        let same = |entry: &&mut Entry| entry.open != open && entry.item.id == id;
        if let Some(entry) = entries.iter_mut().find(same) {
            entry.open = open;
            entry.word();
            entry.line.unread("");
            let inside = std::mem::take(&mut entry.inside);
            if inside.iter().any(|entry| entry.line.focused()) {
                focus(&entry.line.widget);
            }
            for entry in inside {
                entry.remove(&self.page);
            }
        }
        self.entries.replace(entries);
    }

    pub fn open(&self) -> Vec<String> {
        let entries = self.entries.borrow();
        let open = entries.iter().filter(|entry| entry.open);
        open.map(|entry| entry.item.id.clone()).collect()
    }

    pub fn calm(&self, busy: impl Fn(&Key) -> bool) {
        if !busy(&Key::Item(self.list.name.clone(), String::new())) {
            self.head.end("");
        }
        for entry in self.entries.borrow().iter() {
            if !busy(&entry.key) {
                entry.line.end("");
            }
        }
        self.tiles.iter().for_each(|tiles| tiles.calm(&busy));
    }
}
