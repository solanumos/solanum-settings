use std::cell::RefCell;
use std::rc::Rc;

use settings_core::chords;
use settings_core::question::Question;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;

use crate::dialog::{self, caption};

const HELD: [(gdk::ModifierType, &str); 4] = [
    (gdk::ModifierType::SUPER_MASK, "Super"),
    (gdk::ModifierType::CONTROL_MASK, "Ctrl"),
    (gdk::ModifierType::ALT_MASK, "Alt"),
    (gdk::ModifierType::SHIFT_MASK, "Shift"),
];
const MODIFIERS: [&str; 6] = ["Shift", "Control", "Alt", "Super", "Meta", "Hyper"];
const WIDE: i32 = 48;

enum Heard {
    Wait,
    Cancel,
    Chord(String),
}

fn modifier(name: &str) -> bool {
    let first = name.split('_').next().unwrap_or(name);
    MODIFIERS.contains(&first) || name.starts_with("ISO_Level") || name.ends_with("_Lock")
}

fn plain(display: &gdk::Display, key: gdk::Key, code: u32) -> gdk::Key {
    let keys = display.map_keycode(code).into_iter().flatten();
    let mut plain = keys.filter(|(entry, _)| entry.level() == 0);
    plain.next().map_or(key, |(_, plain)| plain)
}

fn heard(display: &gdk::Display, key: gdk::Key, code: u32, state: gdk::ModifierType) -> Heard {
    let held = HELD.iter().filter(|(mask, _)| state.contains(*mask));
    let held: Vec<&str> = held.map(|(_, word)| *word).collect();
    if key == gdk::Key::Escape && held.is_empty() {
        return Heard::Cancel;
    }
    if key.name().is_none_or(|name| modifier(&name)) {
        return Heard::Wait;
    }
    match plain(display, key, code).name() {
        Some(name) => Heard::Chord([held, vec![name.as_str()]].concat().join("+")),
        None => Heard::Wait,
    }
}

fn words(question: &Question) -> String {
    let mut items = question.items.iter().map(String::as_str);
    let (kept, why) = (items.next(), items.next());
    match (kept.unwrap_or_default(), why.unwrap_or_default()) {
        ("", "") => t("Press them now, or Esc to leave it", &[]),
        (kept, "") => t("Press them now, or Esc to keep %s", &[&kept]),
        (_, why) => why.to_string(),
    }
}

pub fn ask(
    parent: &gtk::ApplicationWindow,
    question: &Question,
    answered: impl FnOnce(Option<String>) + 'static,
) {
    let said = caption(&words(question), "help");
    said.set_wrap(true);
    said.set_max_width_chars(WIDE);
    let window = dialog::window(parent, &question.text, &said);
    let answered = Rc::new(RefCell::new(Some(answered)));
    let answer = move |chord: Option<String>| {
        let answered = answered.take();
        if let Some(answered) = answered {
            answered(chord);
        }
    };
    let (own, chosen) = (window.downgrade(), answer.clone());
    dialog::keys(&window).connect_key_pressed(move |_, key, code, state| {
        let Some(window) = own.upgrade() else {
            return glib::Propagation::Proceed;
        };
        match heard(&WidgetExt::display(&window), key, code, state) {
            Heard::Wait => {}
            Heard::Cancel => window.close(),
            Heard::Chord(chord) => match chords::fits(&chord) {
                Ok(chord) => {
                    chosen(Some(chord));
                    window.close();
                }
                Err(why) => {
                    said.set_text(&why);
                    said.announce(&why, gtk::AccessibleAnnouncementPriority::High);
                }
            },
        }
        glib::Propagation::Stop
    });
    window.connect_close_request(move |_| {
        answer(None);
        glib::Propagation::Proceed
    });
    window.present();
    if let Some(toplevel) = window.surface().and_downcast::<gdk::Toplevel>() {
        toplevel.inhibit_system_shortcuts(None::<&gdk::Event>);
    }
}
