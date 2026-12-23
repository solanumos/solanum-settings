use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use settings_core::job::Key;
use settings_core::list::{Action, Item, List};
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk};
use solanum_common::look::{self, Mark};
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::dialog::caption;
use crate::entry::{How, Press};
use crate::flow::{Flow, WIDE, grown};
use crate::ink::dashes;
use crate::line::Line;
use crate::print::Print;

const HIGH: i32 = 126;
const LAST: &str = "last";
pub const REMOVE: &str = "remove";

pub enum Went {
    Taken,
    Off(i32),
    Nowhere,
}

pub struct Tile {
    pub key: Key,
    pub item: Item,
    pub button: gtk::Button,
    root: gtk::Overlay,
    line: gtk::Box,
    mark: RefCell<Option<Mark>>,
    print: Option<Print>,
    high: i32,
    words: String,
}

pub struct Tiles {
    pub line: Rc<Line>,
    list: List,
    end: Option<Item>,
    shelf: gtk::Box,
    flow: Flow,
    all: RefCell<Vec<Rc<Tile>>>,
    last: Cell<usize>,
    press: Press,
}

fn more(item: &Item, key: &Key, press: &Press) -> gtk::Button {
    let mut others = others(item);
    let removes = others.next().is_some_and(|action| action.name == REMOVE);
    let only = removes && others.next().is_none();
    let button = gtk::Button::builder()
        .label(t(if only { "Remove" } else { "More" }, &[]))
        .focusable(false)
        .halign(gtk::Align::End)
        .valign(gtk::Align::End)
        .build();
    button.add_css_class("more");
    let (key, press) = (key.clone(), press.clone());
    button.connect_clicked(move |_| press(&key, if only { How::Remove } else { How::More }));
    button
}

fn asks_more(root: &gtk::Overlay, key: &Key, press: &Press) {
    let click = gtk::GestureClick::builder()
        .button(gdk::BUTTON_SECONDARY)
        .build();
    let (key, press) = (key.clone(), press.clone());
    click.connect_released(move |_, _, _, _| press(&key, How::More));
    root.add_controller(click);
}

fn printed(root: &gtk::Overlay, high: i32, path: &Path) -> Print {
    let print = Print::new(grown(root, WIDE), high);
    print.widget.set_width_request(-1);
    print.show(path);
    print
}

pub fn others(item: &Item) -> impl Iterator<Item = &Action> {
    let first = match item.id.is_empty() {
        true => item.actions.len(),
        false => usize::from(!item.now),
    };
    item.actions.iter().skip(first)
}

impl Tile {
    fn new(item: &Item, key: Key, press: &Press) -> Tile {
        let button = gtk::Button::builder().focus_on_click(false).build();
        button.add_css_class("face");
        let (own, pressed) = (key.clone(), press.clone());
        button.connect_clicked(move |button| {
            button.grab_focus();
            pressed(&own, How::First);
        });
        let root = gtk::Overlay::builder().child(&button).build();
        root.add_css_class("spot");
        if others(item).next().is_some() {
            root.add_overlay(&more(item, &key, press));
            asks_more(&root, &key, press);
        }
        let high = grown(&root, HIGH);
        let print = item.picture.as_deref();
        let print = print.map(|path| printed(&root, high, path));
        let tile = Tile {
            key,
            item: item.clone(),
            button,
            root,
            line: gtk::Box::new(gtk::Orientation::Horizontal, 8),
            mark: RefCell::default(),
            print,
            high,
            words: format!("{} {}", item.label, item.keywords).to_lowercase(),
        };
        tile.dress();
        tile
    }

    fn dress(&self) {
        let item = &self.item;
        let word = if item.now { item.value.as_str() } else { "" };
        let said = [word, &item.detail]
            .into_iter()
            .filter(|said| !said.is_empty());
        self.button.update_property(&[
            gtk::accessible::Property::Label(&item.label),
            gtk::accessible::Property::Description(&said.collect::<Vec<_>>().join(". ")),
        ]);
        if item.id.is_empty() {
            self.line.set_halign(gtk::Align::Center);
            self.line.set_valign(gtk::Align::Center);
            self.line.append(&caption(&item.label, "word"));
            let dashes = dashes();
            dashes.set_content_height(self.high);
            let face = gtk::Overlay::builder().child(&dashes).build();
            face.add_overlay(&self.line);
            self.button.set_child(Some(&face));
            self.root.set_valign(gtk::Align::Start);
            self.root.add_css_class("last");
            return;
        }
        let (name, tag) = (caption(&item.label, "label"), caption(word, "word"));
        tag.set_visible(!word.is_empty());
        self.line.add_css_class("name");
        self.line.append(&name);
        self.line.append(&tag);
        let Some(print) = &self.print else {
            name.set_wrap(true);
            name.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
            return self.button.set_child(Some(&self.line));
        };
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let whole = [item.label.as_str(), &item.detail].join("\n");
        self.button.set_tooltip_text(Some(whole.trim_end()));
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(&print.widget);
        column.append(&self.line);
        self.button.set_child(Some(&column));
        self.root.add_css_class("picture");
        if item.now {
            self.root.add_css_class("now");
        }
    }

    fn fits(&self, item: &Item) -> bool {
        self.item == *item && self.high == grown(&self.root, HIGH)
    }

    pub fn wait(&self, waits: bool) {
        let mut shown = self.mark.borrow_mut();
        if waits && shown.is_none() {
            let mark = Mark::new(Status::Running);
            let name = self.line.first_child();
            self.line.insert_child_after(mark.widget(), name.as_ref());
            shown.replace(mark);
        } else if let Some(mark) = shown.take_if(|_| !waits) {
            self.line.remove(mark.widget());
        }
    }

    fn focused(&self) -> bool {
        self.button.is_focus()
    }

    fn shown(&self) -> bool {
        self.root.get_visible()
    }
}

impl Tiles {
    pub fn new(list: &List, press: &Press) -> Tiles {
        let row = look::Row::note(&t(&list.label, &[]), "");
        row.set_activatable(true);
        row.add_css_class("shelf");
        row.set_visible(false);
        let (shelf, flow) = (
            gtk::Box::new(gtk::Orientation::Horizontal, 0),
            Flow::default(),
        );
        shelf.set_layout_manager(Some(flow.clone()));
        if let Some(column) = row.child().and_downcast::<gtk::Box>() {
            column
                .first_child()
                .iter()
                .for_each(|line| line.set_visible(false));
            column.append(&shelf);
        }
        Tiles {
            line: Rc::new(Line::new(row, "")),
            list: list.clone(),
            end: list.end(),
            shelf,
            flow,
            all: RefCell::default(),
            last: Cell::new(0),
            press: press.clone(),
        }
    }

    pub fn tile(&self, key: &Key) -> Option<Rc<Tile>> {
        let all = self.all.borrow();
        all.iter().find(|tile| tile.key == *key).cloned()
    }

    fn shown(&self) -> Vec<Rc<Tile>> {
        let all = self.all.borrow();
        all.iter().filter(|tile| tile.shown()).cloned().collect()
    }

    fn made(&self, item: &Item, before: &[Rc<Tile>]) -> Rc<Tile> {
        let (list, id) = (self.list.name.clone(), item.id.clone());
        let key = match id.is_empty() {
            true => Key::Inside(list, id, LAST.to_string()),
            false => Key::Item(list, id),
        };
        let tile = Tile::new(item, key, &self.press);
        let old = before.iter().find(|old| old.item.id == item.id);
        let same = old.filter(|old| old.item.picture == item.picture && old.high == tile.high);
        if let (Some(print), Some(old)) = (&tile.print, same.and_then(|old| old.print.as_ref())) {
            print.like(old);
        }
        Rc::new(tile)
    }

    pub fn show(&self, items: &[Item], busy: &dyn Fn(&Key) -> bool) -> Vec<Rc<Tile>> {
        let before = self.all.take();
        let was = before.iter().position(|tile| tile.focused());
        let itself = self.line.widget.is_focus();
        let mut made = Vec::new();
        let mut above: Option<gtk::Widget> = None;
        let mut now = Vec::with_capacity(items.len() + 1);
        for item in items.iter().chain(self.end.iter()) {
            let kept = before.iter().find(|tile| tile.fits(item)).cloned();
            let tile = kept.unwrap_or_else(|| {
                let tile = self.made(item, &before);
                made.push(tile.clone());
                tile
            });
            tile.wait(busy(&tile.key));
            tile.root.insert_after(&self.shelf, above.as_ref());
            above = Some(tile.root.clone().upcast());
            now.push(tile);
        }
        let words: Vec<&str> = self.list.keywords.iter().map(String::as_str).collect();
        let names = now.iter().map(|tile| tile.words.as_str());
        let words: Vec<&str> = words.into_iter().chain(names).collect();
        self.line.widget.clone().keywords(&words);
        self.line.widget.set_visible(!now.is_empty());
        self.line.widget.changed();
        if let Some(was) = was {
            let same = now
                .iter()
                .position(|tile| tile.item.id == before[was].item.id);
            let most = items.len().max(1) - 1;
            let next = same.unwrap_or(was.min(most));
            now.get(next).iter().for_each(|tile| self.to(tile, next));
        } else if itself {
            now.first().iter().for_each(|tile| self.to(tile, 0));
        }
        for tile in &before {
            if !now.iter().any(|kept| Rc::ptr_eq(kept, tile)) {
                self.shelf.remove(&tile.root);
            }
        }
        self.all.replace(now);
        made
    }

    fn to(&self, tile: &Tile, at: usize) {
        self.last.set(at);
        tile.button.grab_focus();
    }

    pub fn bare(&self) -> bool {
        self.shown().is_empty()
    }

    pub fn focused(&self) -> bool {
        self.shown().iter().any(|tile| tile.focused())
    }

    pub fn hold(&self) {
        let at = self.shown().iter().position(|tile| tile.focused());
        self.last.set(at.unwrap_or(self.last.get()));
    }

    pub fn enter(&self, from: i32) -> bool {
        let shown = self.shown();
        let across = self.flow.across();
        let at = match from {
            1 => 0,
            -1 => shown.len().saturating_sub(1) / across * across,
            _ => self.last.get().min(shown.len().saturating_sub(1)),
        };
        shown.get(at).iter().for_each(|tile| self.to(tile, at));
        !shown.is_empty()
    }

    pub fn key(&self, key: gdk::Key) -> Went {
        let shown = self.shown();
        let Some(at) = shown.iter().position(|tile| tile.focused()) else {
            return Went::Nowhere;
        };
        let (across, end) = (self.flow.across(), shown.len() - 1);
        let mirrored = self.shelf.direction() == gtk::TextDirection::Rtl;
        let to = match key {
            gdk::Key::Left | gdk::Key::KP_Left if mirrored => (at + 1).min(end),
            gdk::Key::Right | gdk::Key::KP_Right if mirrored => at.saturating_sub(1),
            gdk::Key::Left | gdk::Key::KP_Left => at.saturating_sub(1),
            gdk::Key::Right | gdk::Key::KP_Right => (at + 1).min(end),
            gdk::Key::Home | gdk::Key::KP_Home => 0,
            gdk::Key::End | gdk::Key::KP_End => end,
            gdk::Key::Up | gdk::Key::KP_Up if at < across => return Went::Off(-1),
            gdk::Key::Up | gdk::Key::KP_Up => at - across,
            gdk::Key::Down | gdk::Key::KP_Down if at / across == end / across => {
                return Went::Off(1);
            }
            gdk::Key::Down | gdk::Key::KP_Down => (at + across).min(end),
            _ => return self.pressed(&shown[at], key),
        };
        self.to(&shown[to], to);
        Went::Taken
    }

    fn pressed(&self, tile: &Tile, key: gdk::Key) -> Went {
        let how = match key {
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => How::First,
            gdk::Key::space | gdk::Key::KP_Space => How::More,
            gdk::Key::Delete | gdk::Key::KP_Delete => How::Remove,
            _ => return Went::Nowhere,
        };
        (self.press)(&tile.key, how);
        Went::Taken
    }

    pub fn seek(&self, words: &str) {
        let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
        let found = |tile: &Rc<Tile>| words.iter().all(|word| tile.words.contains(word));
        let all = self.all.borrow();
        let none = !all.iter().any(found);
        for tile in all.iter() {
            tile.root.set_visible(none || found(tile));
        }
    }

    pub fn calm(&self, busy: impl Fn(&Key) -> bool) {
        for tile in self.all.borrow().iter() {
            tile.wait(busy(&tile.key));
        }
    }
}
