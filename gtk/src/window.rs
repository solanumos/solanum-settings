use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

use settings_core::job::Key;
use settings_core::keys::{self, Hint};
use settings_core::model::{Model, Told};
use settings_core::pages::{self, Page};
use settings_core::row::{Kind, Row};
use solanum_common::log;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::look::{self, Frame};
use solanum_common::words::t;

use crate::notice::Notice;
use crate::rows::Shown;
use crate::sheet;

const WIDE: i32 = 1100;
const HIGH: i32 = 700;
const SLOW: Duration = Duration::from_millis(400);

pub struct Window {
    window: gtk::ApplicationWindow,
    frame: Frame,
    notice: Notice,
    model: Model,
    shown: RefCell<HashMap<String, Rc<Shown>>>,
    leaving: Cell<bool>,
}

fn words(rows: &[&Row]) -> Vec<String> {
    let mut words = Vec::new();
    for row in rows {
        words.push(t(&row.label, &[]));
        words.extend(row.keywords.iter().cloned());
    }
    words
}

fn sidebar(widget: &gtk::Widget) -> Option<gtk::ListBox> {
    let list = widget.downcast_ref::<gtk::ListBox>();
    if let Some(list) = list.filter(|list| list.has_css_class("pages")) {
        return Some(list.clone());
    }
    std::iter::successors(widget.first_child(), |child| child.next_sibling())
        .find_map(|child| sidebar(&child))
}

impl Window {
    pub fn open(app: &gtk::Application) -> Rc<Window> {
        let window = gtk::ApplicationWindow::new(app);
        window.set_title(Some(&t("Settings", &[])));
        window.set_default_size(WIDE, HIGH);
        let model = Model::start(settings_core::load().here(), |told| {
            glib::idle_add_once(move || {
                if let Some(window) = crate::open() {
                    window.told(told);
                }
            });
        });
        let window = Rc::new(Window {
            window,
            frame: Frame::new(),
            notice: Notice::new(),
            model,
            shown: RefCell::default(),
            leaving: Cell::new(false),
        });
        window.fill();
        window.listen();
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        window.frame.widget().set_vexpand(true);
        column.append(window.frame.widget());
        column.append(window.notice.widget());
        window.window.set_child(Some(&column));
        window
    }

    fn fill(self: &Rc<Self>) {
        for page in pages::all() {
            let rows = self.model.settings().rows.iter();
            let rows: Vec<&Row> = rows.filter(|row| row.page == page.id).collect();
            if !rows.is_empty() {
                self.page(&page, &rows);
            }
        }
        if let Some(list) = sidebar(self.frame.widget().upcast_ref()) {
            list.invalidate_headers();
            self.hints(&list, &keys::PAGES);
        }
    }

    fn hints(&self, widget: &impl IsA<gtk::Widget>, hints: &[Hint]) {
        let words: Vec<(&str, String)> = hints
            .iter()
            .map(|(keys, word)| (*keys, t(word, &[])))
            .collect();
        let pairs: Vec<(&str, &str)> = words
            .iter()
            .map(|(keys, word)| (*keys, word.as_str()))
            .collect();
        self.frame.hints(widget, &pairs);
    }

    fn page(self: &Rc<Self>, page: &Page, rows: &[&Row]) {
        let group = if page.group == page.label {
            String::new()
        } else {
            t(page.group, &[])
        };
        self.frame.group(&group);
        let sheet = self
            .frame
            .page(page.id, &t(page.label, &[]), &t(page.help, &[]));
        let words = words(rows);
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let window = Rc::downgrade(self);
        sheet.later(&words, move |sheet| {
            if let Some(window) = window.upgrade() {
                window.build(sheet);
            }
        });
    }

    fn build(self: &Rc<Self>, sheet: &look::Page) {
        let mut section = "";
        for row in self
            .model
            .settings()
            .rows
            .iter()
            .filter(|row| row.page == sheet.id())
        {
            if row.section != section {
                section = &row.section;
                sheet.heading(&t(section, &[]));
            }
            let window = Rc::downgrade(self);
            let name = row.name.clone();
            let shown = Shown::new(row, move |value| changed(&window, &name, value));
            sheet.add(&shown.line.widget);
            self.hints(&shown.line.widget, keys::hints(row.kind));
            self.shown
                .borrow_mut()
                .insert(row.name.clone(), Rc::new(shown));
        }
        self.model.look(sheet.id());
    }

    fn listen(self: &Rc<Self>) {
        let window = Rc::downgrade(self);
        self.frame.on_page(move |page| {
            if let Some(window) = window.upgrade() {
                window.calm(page);
                window.model.look(page);
            }
        });
        let window = Rc::downgrade(self);
        self.window.connect_close_request(move |shown| {
            let working = |window: &Rc<Window>| window.model.working();
            let window = window.upgrade().filter(working);
            if let Some(window) = &window {
                window.leaving.set(true);
                shown.set_visible(false);
            }
            glib::Propagation::from(window.is_some())
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let asked = self.window.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| {
            let window = asked.upgrade().filter(|_| key == gdk::Key::question);
            glib::Propagation::from(window.is_some_and(|window| sheet::asked(&window)))
        });
        self.window.add_controller(keys);
        let window = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |active| {
            if let Some(window) = window.upgrade().filter(|_| active.is_active()) {
                window.model.look(&window.frame.current());
            }
        });
    }

    fn named(&self, name: &str) -> Option<Rc<Shown>> {
        self.shown.borrow().get(name).cloned()
    }

    fn told(&self, told: Told) {
        match told {
            Told::Value(name, value) => {
                let key = Key::Row(name.clone());
                let shown = self.named(&name).filter(|_| !self.model.busy(&key));
                if let Some(shown) = shown {
                    shown.read(&value);
                }
            }
            Told::Done(Key::Row(name), done) => {
                let Some(shown) = self.named(&name) else {
                    return;
                };
                let why = done.err().unwrap_or_default();
                shown.line.end(&why);
                if !why.is_empty() && !shown.line.widget.is_mapped() {
                    self.notice.say(&shown.line.widget.label(), &why);
                }
                if !why.is_empty() {
                    log::warn(format_args!("{name}: {why}"));
                }
                if self.leaving.get() && !self.model.working() {
                    self.window.destroy();
                }
            }
            _ => {}
        }
    }

    fn calm(&self, page: &str) {
        for shown in self.shown.borrow().values() {
            if shown.row.page != page && !self.model.busy(&Key::Row(shown.row.name.clone())) {
                shown.line.end("");
            }
        }
    }

    fn slow(self: &Rc<Self>, name: &str) {
        let (window, name) = (Rc::downgrade(self), name.to_string());
        glib::timeout_add_local_once(SLOW, move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            let shown = window.named(&name);
            if let Some(shown) = shown.filter(|_| window.model.busy(&Key::Row(name.clone()))) {
                shown.line.wait("");
            }
        });
    }

    pub fn present(&self) {
        self.leaving.set(false);
        self.window.present();
    }

    pub fn go(&self, page: &str, row: Option<&str>) {
        let whole = row.map(|word| format!("{page}.{word}"));
        let named = |name: &str| {
            self.model
                .settings()
                .rows
                .iter()
                .find(|row| row.name == name)
        };
        let row = row.and_then(named).or_else(|| named(whole.as_deref()?));
        self.frame.show(row.map_or(page, |row| row.page.as_str()));
        if let Some(shown) = row.and_then(|row| self.named(&row.name)) {
            self.frame.go(&shown.line.widget);
        }
    }
}

fn changed(window: &Weak<Window>, name: &str, value: &str) {
    let Some(window) = window.upgrade() else {
        return;
    };
    let Some(shown) = window.named(name) else {
        return;
    };
    window.notice.hide();
    if shown.row.kind == Kind::Button {
        window.model.change(name, None);
    } else {
        window.model.change(name, Some(value));
    }
    window.slow(name);
}
