use settings_core::question::{Asks, FEW, Question};
use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gio, glib};

use crate::{chord, long, many};

type Found<T> = Result<T, glib::Error>;

fn path(file: &gio::File) -> Option<String> {
    let path = file.path()?;
    Some(path.to_string_lossy().into_owned())
}

fn one(found: Found<gio::File>) -> Option<String> {
    path(&found.ok()?)
}

fn several(found: Found<gio::ListModel>) -> Option<String> {
    let files = found.ok()?;
    let files = files.iter::<gio::File>().flatten();
    let paths: Vec<String> = files.filter_map(|file| path(&file)).collect();
    (!paths.is_empty()).then(|| paths.join("\n"))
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
    match question.asks {
        Asks::Files => {
            dialog.open_multiple(Some(window), never, move |found| answered(several(found)));
        }
        Asks::Folder => {
            dialog.select_folder(Some(window), never, move |found| answered(one(found)));
        }
        _ => dialog.open(Some(window), never, move |found| answered(one(found))),
    }
}

pub fn ask(
    window: &gtk::ApplicationWindow,
    question: &Question,
    word: &str,
    answered: impl FnOnce(Option<String>) + 'static,
) {
    let items = question.items.clone();
    let first = items.first().map_or("", String::as_str);
    match question.asks {
        Asks::Sure if items.len() > FEW => many::ask(window, question, answered),
        Asks::Sure if question.long() => long::ask(window, question, answered),
        Asks::Sure => {
            let words: Vec<&str> = question.items.iter().map(String::as_str).collect();
            look::choose_or(window, &question.text, &words, &question.leave, move |at| {
                answered(at.and_then(|at| items.get(at).cloned()));
            });
        }
        Asks::Text => {
            let ends = [word, question.leave.as_str()];
            look::input_or(window, &question.text, first, ends, answered);
        }
        Asks::Password => look::password_as(window, &question.text, word, answered),
        Asks::File | Asks::Folder | Asks::Files => file(window, question, answered),
        Asks::Keys => chord::ask(window, question, answered),
    }
}
