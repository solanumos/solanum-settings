use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

use settings_core::Part;
use settings_core::job::{self, Key, READ, SLOW};
use settings_core::keys::{self, Said};
use settings_core::list::{Action, Item, List, REMOVE};
use settings_core::model::{Model, Told};
use settings_core::pages::{self, Page};
use settings_core::question::{Asks, Question};
use settings_core::row::{Choice, Kind, Row};
use settings_core::search;
use settings_core::sent::Sent;
use settings_core::whys::Whys;
use solanum_common::events::Event;
use solanum_common::log;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::look::{self, Frame, Heading};
use solanum_common::sway::Sway;
use solanum_common::words::t;

use crate::aim::Aim;
use crate::ask::ask;
use crate::code;
use crate::entry::How;
use crate::find;
use crate::items::Listed;
use crate::line::Line;
use crate::notice::Notice;
use crate::rows::Shown;
use crate::run::Run;
use crate::sheet;
use crate::start::{PATIENCE, Start};
use crate::tiles::{Tile, Went};

const WIDE: i32 = 1180;
const HIGH: i32 = 720;
const EDGE: i32 = 16;
const DRAWN: u32 = 2;

pub struct Window {
    window: gtk::ApplicationWindow,
    frame: Frame,
    notice: Notice,
    model: Model,
    rows: RefCell<HashMap<String, Rc<Shown>>>,
    lists: RefCell<HashMap<String, Rc<Listed>>>,
    runs: RefCell<HashMap<Key, Rc<Run>>>,
    values: RefCell<HashMap<String, String>>,
    whys: RefCell<Whys>,
    aim: Aim,
    before: glib::WeakRef<gtk::Widget>,
    lent: glib::WeakRef<look::Row>,
    start: Start,
    leaving: Cell<bool>,
    asked: RefCell<HashSet<Key>>,
    sent: RefCell<Sent>,
    refused: RefCell<Option<Rc<Line>>>,
}

fn inside(focus: &gtk::Widget) -> bool {
    focus.ancestor(look::Row::static_type()).is_some()
}

fn walks(key: gdk::Key) -> bool {
    matches!(
        key,
        gdk::Key::Up
            | gdk::Key::Down
            | gdk::Key::Left
            | gdk::Key::Right
            | gdk::Key::Home
            | gdk::Key::End
            | gdk::Key::Page_Up
            | gdk::Key::Page_Down
            | gdk::Key::Tab
            | gdk::Key::Return
            | gdk::Key::KP_Enter
            | gdk::Key::space
    )
}

fn room() -> (i32, i32) {
    let all = Sway::connect().and_then(|mut sway| sway.workspaces());
    let here = all.ok().into_iter().flatten().find(|each| each.focused);
    here.map_or((WIDE, HIGH), |here| {
        let less = |side: i32| side - 2 * EDGE;
        (
            WIDE.min(less(here.rect.width)),
            HIGH.min(less(here.rect.height)),
        )
    })
}

impl Window {
    pub fn open(app: &gtk::Application) -> Rc<Window> {
        let window = gtk::ApplicationWindow::new(app);
        window.set_title(Some(&t("Settings", &[])));
        let (wide, high) = room();
        window.set_default_size(wide, high);
        let model = Model::start(settings_core::load().here(), |told| {
            glib::idle_add_once(move || {
                if let Some(window) = crate::open() {
                    window.told(told);
                }
            });
        });
        let frame = Frame::new();
        let window = Rc::new(Window {
            window,
            start: Start::on(&frame),
            frame,
            notice: Notice::new(),
            model,
            rows: RefCell::default(),
            lists: RefCell::default(),
            runs: RefCell::default(),
            values: RefCell::default(),
            whys: RefCell::default(),
            aim: Aim::default(),
            before: glib::WeakRef::new(),
            lent: glib::WeakRef::new(),
            leaving: Cell::new(false),
            asked: RefCell::default(),
            sent: RefCell::default(),
            refused: RefCell::default(),
        });
        window.fill();
        window.listen();
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        window.frame.widget().set_vexpand(true);
        column.append(window.frame.widget());
        column.append(window.notice.widget());
        window.window.set_child(Some(&column));
        find::keep_in_view(&window.window, window.frame.widget());
        window.begin(None);
        window
    }

    fn begin(self: &Rc<Self>, sent: Option<&str>) {
        self.start.begin(sent);
        if self.free() {
            self.wait();
        }
        let window = Rc::downgrade(self);
        glib::idle_add_local_once(move || settle(&window));
        self.settle_late();
    }

    fn settle_late(self: &Rc<Self>) {
        let window = Rc::downgrade(self);
        glib::timeout_add_local_once(PATIENCE, move || settle(&window));
    }

    fn fill(self: &Rc<Self>) {
        for page in pages::all() {
            if self.model.settings().shows(page.id) {
                self.page(&page);
            }
        }
        if let Some(list) = find::classed::<gtk::ListBox>(self.frame.widget(), "pages") {
            list.invalidate_headers();
            self.hints(&list, &keys::said(&keys::PAGES));
        }
    }

    fn hints(&self, widget: &impl IsA<gtk::Widget>, hints: &[Said]) {
        let pairs: Vec<(&str, &str)> = hints
            .iter()
            .map(|(keys, word)| (*keys, word.as_str()))
            .collect();
        self.frame.hints(widget, &pairs);
    }

    fn entry_hints(&self, widget: &gtk::Widget, item: &Item) {
        match widget.is::<look::Row>() {
            true => self.hints(widget, &keys::item(item)),
            false => self.hints(widget, &keys::tile(item)),
        }
    }

    fn page(self: &Rc<Self>, page: &Page) {
        let group = if page.group == page.label {
            String::new()
        } else {
            t(page.group, &[])
        };
        self.frame.group(&group);
        let sheet = self
            .frame
            .page(page.id, &t(page.label, &[]), &t(page.help, &[]));
        let words = search::words(&self.model.settings().parts(page.id));
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let window = Rc::downgrade(self);
        sheet.later(&words, move |sheet| {
            if let Some(window) = window.upgrade() {
                window.build(sheet);
            }
        });
    }

    fn build(self: &Rc<Self>, sheet: &look::Page) {
        for group in self.model.settings().groups(sheet.id()) {
            if !group.headed() {
                let heading = Heading::new(&t(group.text, &[]));
                sheet.heading(match group.shared {
                    true => heading.whose(&t("All users", &[])),
                    false => heading,
                });
            }
            for part in &group.parts {
                match part {
                    Part::Row(row) => {
                        let shown = self.row(row, group.shared);
                        sheet.add(&shown.line.widget);
                    }
                    Part::List(list) => self.list(list, sheet, group.text),
                }
            }
        }
        self.fit();
        match sheet.id() == self.frame.current() {
            true => self.model.look(sheet.id()),
            false => self.model.read(sheet.id()),
        }
    }

    fn row(self: &Rc<Self>, row: &Row, shared: bool) -> Rc<Shown> {
        let window = Rc::downgrade(self);
        let name = row.name.clone();
        let changed = move |value: &str| changed(&window, &name, value);
        let shown = Rc::new(Shown::new(row, shared, changed));
        self.hints(&shown.line.widget, &keys::row(row));
        let name = row.name.clone();
        self.rows.borrow_mut().insert(name, shown.clone());
        shown
    }

    fn list(self: &Rc<Self>, list: &List, sheet: &look::Page, over: &str) {
        let window = Rc::downgrade(self);
        let press = move |key: &Key, how: How| pressed(&window, key, how);
        let listed = Listed::new(list, sheet, over, Rc::new(press));
        self.hints(&listed.head().widget, &keys::item(&list.head()));
        let listed = Rc::new(listed);
        let late = Rc::downgrade(&listed);
        glib::timeout_add_local_once(SLOW, move || {
            late.upgrade().iter().for_each(|listed| listed.looks());
        });
        self.lists.borrow_mut().insert(list.name.clone(), listed);
    }

    fn fit(self: &Rc<Self>) {
        for told in self.fit_lists() {
            self.told(told);
        }
        let values = self.values.borrow();
        let value = |name: &str| values.get(name).cloned();
        let known = |name: &str| self.model.settings().known(name, value);
        let mut found = None;
        for (name, shown) in self.rows.borrow().iter() {
            shown.clash(shown.row.clashes(value));
            let fits = shown.row.fitting(known) && self.led(&shown.row);
            if shown.line.widget.get_visible() != fits {
                shown.line.widget.set_visible(fits);
                if fits && self.aim.reached(name) {
                    found = Some(shown.line.clone());
                }
            }
        }
        if let Some(line) = found {
            self.aim.at(&self.frame, &line.widget);
        }
    }

    fn led(&self, row: &Row) -> bool {
        let lists = self.lists.borrow();
        let list = lists.get(&row.after);
        list.is_none_or(|listed| listed.leads())
    }

    fn fit_lists(&self) -> Vec<Told> {
        let (values, lists) = (self.values.borrow(), self.lists.borrow());
        let value = |name: &str| values.get(name).cloned();
        let known = |name: &str| self.model.settings().known(name, value);
        let turned = lists.iter().filter_map(|(name, listed)| {
            let kept = listed.fit(listed.list.fitting(known))?;
            Some(Told::Items(name.clone(), kept))
        });
        turned.collect()
    }

    fn listen(self: &Rc<Self>) {
        if let Some(view) = find::view(self.frame.widget()) {
            let window = Rc::downgrade(self);
            view.vadjustment().connect_upper_notify(move |_| {
                if let Some(window) = window.upgrade() {
                    window.aim.grown();
                }
            });
        }
        let (window, frames) = (Rc::downgrade(self), Cell::new(0));
        self.window.add_tick_callback(move |_, _| {
            frames.set(frames.get() + 1);
            if frames.get() < DRAWN {
                return glib::ControlFlow::Continue;
            }
            if let Some(window) = window.upgrade() {
                window.start.drawn();
                window.settle_late();
            }
            glib::ControlFlow::Break
        });
        let window = Rc::downgrade(self);
        self.frame.on_page(move |page| {
            if let Some(window) = window.upgrade() {
                window.aim.forget();
                window.begin(None);
                window.calm(page);
                window.model.opened(page);
            }
        });
        let window = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            glib::Propagation::from(window.upgrade().is_some_and(|window| window.stays()))
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let window = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            let window = window.upgrade();
            glib::Propagation::from(window.is_some_and(|window| window.key(key, state)))
        });
        self.window.add_controller(keys);
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let window = Rc::downgrade(self);
        click.connect_pressed(move |_, _, _, _| {
            if let Some(window) = window.upgrade() {
                window.start.over();
            }
        });
        self.window.add_controller(click);
        let window = Rc::downgrade(self);
        self.window.connect_focus_widget_notify(move |_| {
            if let Some(window) = window.upgrade() {
                window.focused();
            }
        });
        let window = Rc::downgrade(self);
        self.frame.on_search(move |words| {
            if let Some(window) = window.upgrade() {
                if !words.is_empty() {
                    window.start.over();
                }
                for listed in window.lists.borrow().values() {
                    listed.tiles.iter().for_each(|tiles| tiles.seek(words));
                }
            }
        });
        let window = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |active| {
            let Some(window) = window.upgrade() else {
                return;
            };
            if active.is_active() {
                window.model.look(&window.frame.current());
            } else {
                window.model.rest();
            }
        });
    }

    fn shelf(&self, focus: &gtk::Widget) -> Option<Rc<Listed>> {
        let row = focus.ancestor(look::Row::static_type())?;
        let held = |listed: &&Rc<Listed>| {
            let tiles = listed.tiles.as_ref();
            tiles.is_some_and(|tiles| *tiles.line.widget.upcast_ref::<gtk::Widget>() == row)
        };
        let lists = self.lists.borrow();
        lists.values().find(held).cloned()
    }

    fn focus(&self) -> Option<gtk::Widget> {
        gtk::prelude::RootExt::focus(&self.window)
    }

    fn focused(&self) {
        let focus = self.focus();
        let row = focus.as_ref().filter(|focus| focus.is::<look::Row>());
        if row.is_some() && !self.before.upgrade().is_some_and(|before| inside(&before)) {
            self.settle_in();
        }
        let focus = self.focus();
        let row = focus.as_ref().filter(|focus| focus.is::<look::Row>());
        let listed = row.and_then(|row| self.shelf(row));
        if let Some((listed, row)) = listed.zip(row) {
            let before = self.before.upgrade();
            let from = before.and_then(|before| find::below(row, &before));
            if let Some(tiles) = &listed.tiles {
                tiles.enter(from.unwrap_or(0));
            }
        }
        let focus = self.focus();
        let listed = focus.as_ref().and_then(|focus| self.shelf(focus));
        if let Some(tiles) = listed.as_ref().and_then(|listed| listed.tiles.as_ref()) {
            tiles.hold();
        }
        let left = |lent: &look::Row| !lent.is_focus();
        if let Some(lent) = self.lent.upgrade().filter(left) {
            self.lent.set(None);
            lent.set_focusable(false);
        }
        self.left();
        self.before.set(focus.as_ref());
    }

    fn left(&self) {
        let within = |widget: Option<gtk::Widget>, line: &Rc<Line>| {
            widget.is_some_and(|widget| widget.is_ancestor(&line.widget))
        };
        let left = |line: &mut Rc<Line>| {
            within(self.before.upgrade(), line) && !within(self.focus(), line)
        };
        let line = self.refused.borrow_mut().take_if(left);
        if let Some(line) = line {
            line.end("");
        }
    }

    fn lend(&self, listed: &Listed) -> bool {
        let head = &listed.head().widget;
        if !head.is_mapped() {
            return false;
        }
        head.set_focusable(true);
        self.lent.set(Some(head));
        self.aim.at(&self.frame, head);
        head.is_focus() || head.grab_focus()
    }

    fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> bool {
        if self.focus().is_some_and(|focus| inside(&focus)) {
            self.start.over();
        }
        if key == gdk::Key::question {
            return sheet::asked(&self.window);
        }
        let held = gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::SHIFT_MASK;
        if self.start.stands() && walks(key) && !state.intersects(held) {
            self.start.hurry();
            self.settle_in();
            return !self.start.stands();
        }
        let focus = self.focus().filter(|_| !state.intersects(held));
        let Some(listed) = focus.and_then(|focus| self.shelf(&focus)) else {
            return false;
        };
        let Some(tiles) = &listed.tiles else {
            return false;
        };
        match tiles.key(key) {
            Went::Taken => true,
            Went::Off(way) => {
                find::step(self.frame.widget(), &tiles.line.widget, way);
                true
            }
            Went::Nowhere => false,
        }
    }

    fn running(&self) -> Vec<Key> {
        let whole = |listed: &Rc<Listed>| Key::Item(listed.list.name.clone(), String::new());
        let (runs, lists) = (self.runs.borrow(), self.lists.borrow());
        let runs = runs.iter().filter(|(_, run)| run.running());
        let answers = lists.values().filter(|listed| listed.answers()).map(whole);
        let answers = answers.filter(|key| self.model.busy(key));
        runs.map(|(key, _)| key.clone()).chain(answers).collect()
    }

    fn stays(self: &Rc<Self>) -> bool {
        let running = self.running();
        if !running.is_empty() && !self.leaving.get() {
            let window = self.clone();
            let (question, stop) = job::leaving();
            look::choose(&self.window, &question, &[&stop], move |at| {
                if at.is_some() {
                    window.leaving.set(true);
                    running.iter().for_each(|key| window.model.stop(key));
                    window.window.set_visible(false);
                    if !window.model.working() {
                        window.window.destroy();
                    }
                }
            });
            return true;
        }
        self.window.set_visible(false);
        let working = self.model.working();
        if working {
            self.leaving.set(true);
        }
        working
    }

    fn line(&self, key: &Key) -> Option<(Rc<Line>, String)> {
        match key {
            Key::Row(name) => {
                let shown = self.rows.borrow().get(name).cloned()?;
                Some((shown.line.clone(), shown.row.page.clone()))
            }
            Key::Item(list, _) | Key::Inside(list, ..) => {
                let listed = self.lists.borrow().get(list).cloned()?;
                Some((listed.line(key)?, listed.list.page.clone()))
            }
        }
    }

    fn answering(&self, key: &Key) -> Option<Rc<Listed>> {
        let Key::Item(name, id) = key else {
            return None;
        };
        let listed = self.lists.borrow().get(name).cloned();
        listed.filter(|listed| id.is_empty() && listed.answers())
    }

    fn tile(&self, key: &Key) -> Option<Rc<Tile>> {
        let (Key::Item(list, _) | Key::Inside(list, ..)) = key else {
            return None;
        };
        let listed = self.lists.borrow().get(list).cloned();
        listed.and_then(|listed| listed.tile(key))
    }

    fn label(&self, key: &Key) -> String {
        if let Some(tile) = self.tile(key) {
            return tile.item.label.clone();
        }
        let list = match key {
            Key::Item(name, id) if id.is_empty() => self.model.list(name),
            _ => None,
        };
        if let Some(list) = list {
            return t(&list.label, &[]);
        }
        let line = self.line(key);
        line.map_or(String::new(), |(line, _)| line.widget.label())
    }

    fn told(self: &Rc<Self>, told: Told) {
        match told {
            Told::Options(name, choices) => self.offered(&name, &choices),
            Told::Value(name, value) => self.read(&name, &value),
            Told::Items(name, items) => {
                let listed = self.lists.borrow().get(&name).cloned();
                if let Some(listed) = &listed {
                    self.unread(&listed.list.page, &name, items.as_ref().err());
                }
                let busy = |key: &Key| self.model.busy(key);
                let made = listed.iter().flat_map(|listed| listed.show(&items, &busy));
                for (widget, item) in made {
                    self.entry_hints(&widget, &item);
                }
                if listed.as_ref().is_some_and(|listed| listed.list.hide) {
                    self.fit();
                }
                if listed.is_some_and(|listed| listed.list.page == self.frame.current()) {
                    self.settle_in();
                }
            }
            Told::Inside(name, id, items) => {
                let listed = self.lists.borrow().get(&name).cloned();
                let busy = |key: &Key| self.model.busy(key);
                let made = listed.map(|listed| listed.show_inside(&id, &items, &busy));
                for (widget, item) in made.unwrap_or_default() {
                    self.entry_hints(&widget, &item);
                }
            }
            Told::Said(key, event) => self.heard(&key, &event),
            Told::Asked(key, question) => {
                let (window, own) = (self.clone(), key.clone());
                self.asked.borrow_mut().insert(key.clone());
                self.quiet(&key);
                ask(&self.window, &question, &t("Go on", &[]), move |answer| {
                    window.asked.borrow_mut().remove(&own);
                    window.model.answer(&own, answer);
                    window.slow(own);
                });
            }
            Told::Shown(code) => code::open(&self.window, code),
            Told::Done(key, done) => self.done(&key, &done),
        }
    }

    fn free(&self) -> bool {
        self.start.stands() || self.focus().is_none_or(|focus| inside(&focus))
    }

    fn wait(&self) {
        let page = pages::find(&self.frame.current());
        let page = page.map_or("", |page| page.label);
        self.start.wait(&t(page, &[]));
    }

    fn settle_in(&self) {
        if !self.start.pending() || !self.free() || !self.window.is_mapped() {
            return;
        }
        let page = self.frame.current();
        let landed = match self.start.sent() {
            Some(name) => {
                let listed = self.lists.borrow().get(&name).cloned();
                let listed = listed.filter(|listed| listed.told() || self.start.late());
                listed.map(|listed| listed.land() || self.lend(&listed))
            }
            None => self.landed(&page),
        };
        match landed {
            None => return self.wait(),
            Some(false) if self.start.stands() => find::enter(self.frame.widget()),
            Some(_) => {}
        }
        self.start.over();
    }

    fn landed(&self, page: &str) -> Option<bool> {
        let late = self.start.late();
        for part in self.model.settings().parts(page) {
            let landed = match part {
                Part::Row(row) => {
                    let shown = self.rows.borrow().get(&row.name).cloned();
                    shown.is_some_and(|shown| shown.line.arrive())
                }
                Part::List(list) => {
                    let listed = self.lists.borrow().get(&list.name).cloned();
                    let told = listed.as_ref().is_some_and(|listed| listed.told());
                    if !told && !late {
                        return None;
                    }
                    listed.is_some_and(|listed| listed.arrive())
                }
            };
            if landed {
                return Some(true);
            }
        }
        Some(false)
    }

    fn read(self: &Rc<Self>, name: &str, value: &Result<String, String>) {
        if self.model.busy(&Key::Row(name.to_string())) {
            return;
        }
        let shown = self.rows.borrow().get(name).cloned();
        if let Some(shown) = shown {
            shown.read(value);
            self.unread(&shown.row.page, name, value.as_ref().err());
        }
        let mut values = self.values.borrow_mut();
        let before = match value {
            Ok(value) => values.insert(name.to_string(), value.clone()),
            Err(_) => values.remove(name),
        };
        drop(values);
        if before.as_ref() != value.as_ref().ok() {
            self.fit();
        }
    }

    fn unread(&self, page: &str, name: &str, why: Option<&String>) {
        let mut whys = self.whys.borrow_mut();
        if !whys.told(name, why) {
            return;
        }
        let (rows, lists) = (self.rows.borrow(), self.lists.borrow());
        if let Some(shown) = rows.get(name) {
            let hints = match why {
                Some(_) => keys::said(keys::hints(Kind::Note)),
                None => keys::row(&shown.row),
            };
            self.hints(&shown.line.widget, &hints);
        }
        for (name, why) in whys.once(&self.model.settings().parts(page)) {
            if let Some(shown) = rows.get(name) {
                shown.unread(why);
            } else if let Some(listed) = lists.get(name) {
                listed.head().unread(why);
            }
        }
    }

    fn offered(self: &Rc<Self>, name: &str, choices: &[Choice]) {
        let Some(shown) = self.rows.borrow().get(name).cloned() else {
            return;
        };
        if shown.row.kind != Kind::Arrange {
            shown.offer(choices);
            return;
        }
        let wanted = self.aim.reached(name);
        let page = shown.line.widget.page();
        let Some(page) = page.filter(|_| !shown.same(choices)) else {
            return;
        };
        let mut row = shown.row.clone();
        row.choices = choices.to_vec();
        let (focused, value) = (shown.line.focused(), shown.line.widget.value());
        let fresh = self.row(&row, false);
        fresh.line.widget.set(&value);
        page.insert_before(&fresh.line.widget, &shown.line.widget);
        if wanted || focused {
            self.aim.at(&self.frame, &fresh.line.widget);
        }
        page.remove(&shown.line.widget);
    }

    fn heard(&self, key: &Key, event: &Event) {
        let run = self.runs.borrow().get(key).cloned();
        if let Some(run) = run {
            run.hear(event);
        } else if let Some(listed) = self.answering(key) {
            listed.hear(event);
        } else if let Some(tile) = self.tile(key) {
            tile.wait(true);
        } else if let Some((line, _)) = self.line(key) {
            line.wait(&job::doing(event));
        }
    }

    fn done(self: &Rc<Self>, key: &Key, done: &Result<(), String>) {
        let run = self.runs.borrow().get(key).cloned();
        let why = done.as_ref().err().map_or("", String::as_str);
        let tile = self.tile(key);
        tile.iter().for_each(|tile| tile.wait(false));
        let line = self.line(key).filter(|_| tile.is_none());
        let answered = self.answering(key).is_some_and(|listed| {
            look::spent();
            self.hints(&listed.head().widget, &keys::item(&listed.list.head()));
            let (missed, told) = (listed.missed(), listed.end(done));
            if told && !missed.is_empty() {
                self.notice.say(&self.label(key), &missed);
            }
            told
        });
        let why = if answered { "" } else { why };
        if let Some((line, _)) = &line {
            line.end(if run.is_some() { "" } else { why });
        }
        let lost = run.is_none() && !why.is_empty();
        let seen = match (&run, &line) {
            (Some(run), _) => run.line.widget.is_mapped(),
            (None, Some((line, _))) => line.widget.is_mapped(),
            _ => false,
        };
        if let Some(run) = run {
            run.end(done);
            self.hints(&run.line.widget, &keys::run(false));
            self.settled(key, done.is_ok());
        }
        self.sent.borrow_mut().done(key, done);
        if let Err(why) = done {
            self.refuse(key, why);
        }
        if !why.is_empty() {
            log::warn(format_args!("{key:?}: {why}"));
            if !seen {
                self.notice.say(&self.label(key), why);
            }
        }
        if self.leaving.get() && lost {
            self.present();
        } else if self.leaving.get() && !self.model.working() {
            self.window.destroy();
        }
    }

    fn typed(&self, key: &Key) -> Option<(Rc<Line>, String)> {
        let (line, _) = self.line(key)?;
        let (kind, kept) = match key {
            Key::Row(name) => {
                let kind = self.rows.borrow().get(name)?.row.kind;
                (kind, self.values.borrow().get(name).cloned())
            }
            Key::Item(list, _) | Key::Inside(list, ..) => {
                let listed = self.lists.borrow().get(list).cloned()?;
                let item = listed.item(key)?;
                (item.control?.kind, Some(item.value))
            }
        };
        let typed = matches!(kind, Kind::Time | Kind::Text);
        typed.then(|| (line, kept.unwrap_or_default()))
    }

    fn refuse(&self, key: &Key, why: &str) {
        let Some((line, kept)) = self.typed(key) else {
            return;
        };
        let run = self.runs.borrow().get(key).cloned();
        if run.is_none() && line.focused() {
            let urgent = gtk::AccessibleAnnouncementPriority::High;
            line.widget.announce(why, urgent);
        }
        if run.is_some_and(|run| run.line.focused()) {
            line.widget.grab_focus();
        }
        line.widget.refuse(&kept);
        self.refused.replace(Some(line));
    }

    fn settled(self: &Rc<Self>, key: &Key, well: bool) {
        let Key::Row(name) = key else {
            return;
        };
        let valued = |shown: &Rc<Shown>| shown.row.kind != Kind::Button;
        if !well || !self.rows.borrow().get(name).is_some_and(valued) {
            return;
        }
        let (window, key) = (Rc::downgrade(self), key.clone());
        glib::timeout_add_local_once(READ, move || {
            if let Some(window) = window.upgrade() {
                window.closed(&key);
            }
        });
    }

    fn calm(&self, page: &str) {
        self.sent.take();
        for shown in self.rows.borrow().values() {
            let key = Key::Row(shown.row.name.clone());
            if shown.row.page != page && !self.model.busy(&key) {
                shown.line.end("");
            }
        }
        for listed in self.lists.borrow().values() {
            if listed.list.page != page {
                listed.calm(|key| self.model.busy(key));
                for id in listed.open() {
                    self.turn(listed, &id, false);
                }
            }
        }
    }

    fn quiet(&self, key: &Key) {
        if self.runs.borrow().contains_key(key) || self.answering(key).is_some() {
            return;
        }
        if let Some(tile) = self.tile(key) {
            tile.wait(false);
        } else if let Some((line, _)) = self.line(key) {
            line.end("");
        }
    }

    fn slow(self: &Rc<Self>, key: Key) {
        let window = Rc::downgrade(self);
        glib::timeout_add_local_once(SLOW, move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            if !window.model.busy(&key) || window.asked.borrow().contains(&key) {
                return;
            }
            if let Some(tile) = window.tile(&key) {
                return tile.wait(true);
            }
            if let Some((line, _)) = window.line(&key).filter(|(line, _)| !line.waits()) {
                line.wait("");
            }
        });
    }

    fn starts(self: &Rc<Self>, key: &Key, steps: bool) {
        self.notice.hide();
        if !steps {
            self.slow(key.clone());
            return;
        }
        let Some((line, page)) = self.line(key) else {
            return;
        };
        if self.frame.current() != page {
            self.frame.show(&page);
        }
        if let Some(listed) = self.answering(key) {
            let stop = Action::new("stop", &t("Stop", &[]));
            self.hints(&listed.head().widget, &keys::actions(&[stop], false));
            look::spent();
            return listed.begin();
        }
        let Some(page) = line.widget.page() else {
            return;
        };
        self.closed(key);
        let (window, own) = (Rc::downgrade(self), key.clone());
        let run = Rc::new(Run::new(&self.label(key), move || {
            if let Some(window) = window.upgrade().filter(|window| !window.closed(&own)) {
                window.halt(&own);
            }
        }));
        let (window, own) = (Rc::downgrade(self), key.clone());
        run.on_escape(move || window.upgrade().is_some_and(|window| window.closed(&own)));
        page.insert_after(&run.line.widget, &line.widget);
        self.hints(&run.line.widget, &keys::run(true));
        run.line.widget.grab_focus();
        self.runs.borrow_mut().insert(key.clone(), run);
    }

    fn halt(&self, key: &Key) {
        self.model.stop(key);
        if let Some(run) = self.runs.borrow().get(key) {
            run.stopping();
        } else if let Some(listed) = self.answering(key) {
            listed.stop();
        }
    }

    fn closed(&self, key: &Key) -> bool {
        let run = self.runs.borrow().get(key).cloned();
        let Some(run) = run.filter(|run| !run.running()) else {
            return false;
        };
        self.runs.borrow_mut().remove(key);
        let (widget, focused) = (&run.line.widget, run.line.focused());
        let line = self.line(key).filter(|_| focused);
        let takes = |line: &look::Row| line.get_visible() && line.grab_focus();
        if line.is_some_and(|(line, _)| !takes(&line.widget)) {
            find::step(self.frame.widget(), widget, 1);
        }
        if let Some(page) = widget.page() {
            page.remove(widget);
        }
        true
    }

    fn turn(&self, listed: &Listed, id: &str, open: bool) {
        let name = &listed.list.name;
        listed.turn(id, open);
        if open {
            self.model.enter(name, id);
        } else {
            self.model.leave(name, id);
        }
        let key = Key::Item(name.clone(), id.to_string());
        if let (Some(line), Some(item)) = (listed.line(&key), listed.item(&key)) {
            self.entry_hints(line.widget.upcast_ref(), &item);
        }
    }

    fn chosen(self: &Rc<Self>, key: &Key, action: Action) {
        if let Some((page, row)) = &action.goes {
            self.go(page, Some(row));
            return;
        }
        if action.inside {
            self.inside(key, None);
            return;
        }
        let Some(question) = &action.asks else {
            self.act(key, &action, "");
            return;
        };
        let sent = self.sent.borrow().clone();
        let refused = sent.refused(key, &action.name);
        let question = match refused {
            Some((typed, _)) => question.again(typed),
            None => question.clone(),
        };
        let typed = question.asks == Asks::Text;
        let (window, key) = (self.clone(), key.clone());
        let own = action.clone();
        ask(&self.window, &question, &action.label, move |answer| {
            if let Some(answer) = answer {
                if typed {
                    window.sent.replace(Sent::new(&key, &own.name, &answer));
                }
                window.act(&key, &own, &answer);
            }
        });
    }

    fn inside(&self, key: &Key, open: Option<bool>) {
        let Key::Item(list, id) = key else {
            return;
        };
        let listed = self.lists.borrow().get(list).cloned();
        if let Some(listed) = listed {
            let open = open.unwrap_or_else(|| !listed.open().contains(id));
            self.turn(&listed, id, open);
        }
    }

    fn act(self: &Rc<Self>, key: &Key, action: &Action, text: &str) {
        if self.model.busy(key) {
            return;
        }
        self.starts(key, action.steps);
        self.model.act(key, &action.name, text);
    }

    fn more(self: &Rc<Self>, key: &Key, item: &Item) {
        if !item.whole.is_empty() {
            self.choose(key, &item.label, &item.whole, item.actions.clone());
            return;
        }
        let actions: Vec<Action> = match self.tile(key) {
            Some(_) => item.others().cloned().collect(),
            None => item.actions.iter().skip(1).cloned().collect(),
        };
        if !actions.is_empty() {
            self.choose(key, &item.label, "", actions);
        }
    }

    fn choose(self: &Rc<Self>, key: &Key, title: &str, words: &str, actions: Vec<Action>) {
        let labels: Vec<&str> = actions.iter().map(|action| action.label.as_str()).collect();
        let text = [title, words].join("\n");
        let question = Question {
            leave: Action::left(&actions).to_string(),
            ..Asks::Sure.question(text.trim_end(), &labels)
        };
        let (window, key) = (self.clone(), key.clone());
        ask(&self.window, &question, "", move |answer| {
            let mut actions = actions.into_iter();
            let action = answer.and_then(|answer| actions.find(|action| action.label == answer));
            if let Some(action) = action {
                window.chosen(&key, action);
            }
        });
    }

    fn pressed(self: &Rc<Self>, key: &Key, item: Item, how: How) {
        match how {
            How::First if self.answering(key).is_some() && self.model.busy(key) => self.halt(key),
            How::First if item.id.is_empty() && self.tile(key).is_some() => {
                self.choose(key, &item.label, &item.detail, item.actions.clone());
            }
            How::First => {
                let used = item.now && self.tile(key).is_some();
                if let Some(action) = item.actions.into_iter().next().filter(|_| !used) {
                    self.chosen(key, action);
                }
            }
            How::Remove => {
                let mut actions = item.actions.into_iter();
                if let Some(action) = actions.find(|action| action.name == REMOVE) {
                    self.chosen(key, action);
                }
            }
            How::More => self.more(key, &item),
            How::Close => self.inside(key, Some(false)),
            How::Value(value) => {
                self.act(key, &Action::new(key.sets(), &item.label), value);
            }
        }
    }

    pub fn present(&self) {
        self.leaving.set(false);
        self.window.present();
    }

    fn page_up(&self, page: &str) {
        let here = self.frame.current() == page;
        self.frame.show(page);
        if here {
            self.model.read(page);
        }
    }

    pub fn go(self: &Rc<Self>, page: &str, word: Option<&str>) {
        let settings = self.model.settings();
        let part = word.and_then(|word| settings.named(page, word));
        let (key, page) = match part {
            Some(Part::Row(row)) => (Key::Row(row.name.clone()), row.page.as_str()),
            Some(Part::List(list)) => {
                let key = Key::Item(list.name.clone(), String::new());
                (key, list.page.as_str())
            }
            None => return self.page_up(page),
        };
        self.page_up(page);
        self.start.over();
        if let Key::Row(name) = &key {
            self.aim.want(name);
        }
        let line = self.line(&key).map(|(line, _)| line);
        let line = line.filter(|line| line.widget.get_visible());
        if let Some(line) = &line {
            self.aim.at(&self.frame, &line.widget);
        }
        let stops = line.is_some_and(|line| line.widget.is_focusable());
        if let (Key::Item(name, _), false) = (&key, stops) {
            self.begin(Some(name));
        }
    }
}

fn settle(window: &Weak<Window>) {
    if let Some(window) = window.upgrade() {
        window.settle_in();
    }
}

fn changed(window: &Weak<Window>, name: &str, value: &str) {
    let Some(window) = window.upgrade() else {
        return;
    };
    let Some(shown) = window.rows.borrow().get(name).cloned() else {
        return;
    };
    window.aim.forget();
    let key = Key::Row(name.to_string());
    if !shown.row.events || !window.model.busy(&key) {
        window.starts(&key, shown.row.events);
    }
    let value = (shown.row.kind != Kind::Button).then_some(value);
    window.model.change(name, value);
}

fn pressed(window: &Weak<Window>, key: &Key, how: How) {
    let Some(window) = window.upgrade() else {
        return;
    };
    let (Key::Item(list, _) | Key::Inside(list, ..)) = key else {
        return;
    };
    let listed = window.lists.borrow().get(list).cloned();
    if let Some(item) = listed.and_then(|listed| listed.item(key)) {
        window.pressed(key, item, how);
    }
}
