use solanum_common::events::{Event, Kind};
use solanum_common::look;
use solanum_common::look::gtk;

pub fn ask(
    window: &gtk::ApplicationWindow,
    event: &Event,
    answered: impl FnOnce(Option<String>) + 'static,
) {
    let items = event.items.clone();
    let first = items.first().map_or("", String::as_str);
    match event.kind {
        Kind::Choose => {
            let words: Vec<&str> = event.items.iter().map(String::as_str).collect();
            look::choose(window, &event.text, &words, move |at| {
                answered(at.and_then(|at| items.get(at).cloned()));
            });
        }
        Kind::Password => look::password(window, &event.text, answered),
        _ => look::input(window, &event.text, first, answered),
    }
}
