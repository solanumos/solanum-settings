use std::path::PathBuf;

use settings_core::question::{Asks, Question};
use solanum_common::look;
use solanum_common::look::gtk;
use solanum_common::look::gtk::{gio, glib};

type Found = Result<gio::File, glib::Error>;

fn path(found: Found) -> Option<String> {
    let path: Option<PathBuf> = found
        .ok()
        .and_then(|file| gio::prelude::FileExt::path(&file));
    path.map(|path| path.to_string_lossy().into_owned())
}

fn named(patterns: &[String]) -> Option<gtk::FileFilter> {
    if patterns.is_empty() {
        return None;
    }
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(&patterns.join(", ")));
    for pattern in patterns {
        filter.add_pattern(pattern);
    }
    Some(filter)
}

fn file(
    window: &gtk::ApplicationWindow,
    question: &Question,
    answered: impl FnOnce(Option<String>) + 'static,
) {
    let dialog = gtk::FileDialog::builder().title(&question.text).build();
    dialog.set_default_filter(named(&question.items).as_ref());
    let never = gio::Cancellable::NONE;
    let done = move |found: Found| answered(path(found));
    match question.asks {
        Asks::Folder => dialog.select_folder(Some(window), never, done),
        _ => dialog.open(Some(window), never, done),
    }
}

pub fn ask(
    window: &gtk::ApplicationWindow,
    question: &Question,
    answered: impl FnOnce(Option<String>) + 'static,
) {
    let items = question.items.clone();
    let first = items.first().map_or("", String::as_str);
    match question.asks {
        Asks::Sure => {
            let words: Vec<&str> = question.items.iter().map(String::as_str).collect();
            look::choose(window, &question.text, &words, move |at| {
                answered(at.and_then(|at| items.get(at).cloned()));
            });
        }
        Asks::Text => look::input(window, &question.text, first, answered),
        Asks::Password => look::password(window, &question.text, answered),
        Asks::File | Asks::Folder => file(window, question, answered),
    }
}
