use settings_core::question::{Asks, Question};
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk};

use crate::dialog;

const LINES: usize = 12;
const LETTERS: usize = 1000;
const WIDE: i32 = 640;
const HIGH: i32 = 360;

pub fn fits(question: &Question) -> bool {
    let text = &question.text;
    question.asks == Asks::Sure && (text.lines().count() > LINES || text.len() > LETTERS)
}

fn parts(text: &str) -> (&str, &str) {
    if let Some((title, rest)) = text.split_once('\n') {
        return (title, rest.trim_start_matches('\n'));
    }
    let end = text.find("? ").map_or(0, |at| at + 1);
    let (title, rest) = text.split_at(end);
    (title, rest.trim_start())
}

fn words(text: &str) -> gtk::ScrolledWindow {
    let view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .accepts_tab(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .build();
    view.buffer().set_text(text);
    gtk::ScrolledWindow::builder()
        .child(&view)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .width_request(WIDE)
        .height_request(HIGH)
        .build()
}

pub fn ask(
    parent: &gtk::ApplicationWindow,
    question: &Question,
    answered: impl FnOnce(Option<String>) + 'static,
) {
    let (title, rest) = parts(&question.text);
    let rest = words(rest);
    let (window, buttons) = dialog::window(parent, title, &rest);
    let answer = dialog::once(&window, answered);
    for word in &question.items {
        let button = gtk::Button::with_label(word);
        let (answer, word, closes) = (answer.clone(), word.clone(), window.downgrade());
        button.connect_clicked(move |_| {
            answer(Some(word.clone()));
            if let Some(window) = closes.upgrade() {
                window.close();
            }
        });
        buttons.append(&button);
    }
    dialog::closes_on(&window, &[gdk::Key::Escape]);
    window.present();
}
