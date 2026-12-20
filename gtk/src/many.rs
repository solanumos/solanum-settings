use settings_core::question::Question;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;

use crate::dialog::{self, caption};

pub const FEW: usize = 6;
const WIDE: i32 = 420;
const HIGH: i32 = 320;

fn row(text: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&caption(text, "page")));
    row.update_property(&[gtk::accessible::Property::Label(text)]);
    row
}

fn first(list: &gtk::ListBox) -> Option<gtk::ListBoxRow> {
    let rows = (0..).map_while(|at| list.row_at_index(at));
    rows.into_iter().find(WidgetExt::is_child_visible)
}

fn filtered(items: &[String], search: &gtk::SearchEntry) -> gtk::ListBox {
    let list = gtk::ListBox::new();
    list.add_css_class("pages");
    list.set_selection_mode(gtk::SelectionMode::Browse);
    for item in items {
        list.append(&row(item));
    }
    let (typed, names) = (search.clone(), items.to_vec());
    list.set_filter_func(move |row| {
        let wanted = typed.text().trim().to_lowercase();
        let name = usize::try_from(row.index())
            .ok()
            .and_then(|at| names.get(at));
        name.is_some_and(|name| name.to_lowercase().contains(&wanted))
    });
    let shown = list.clone();
    search.connect_search_changed(move |_| {
        shown.invalidate_filter();
        shown.select_row(first(&shown).as_ref());
    });
    list.select_row(first(&list).as_ref());
    list
}

pub fn ask(
    parent: &gtk::ApplicationWindow,
    question: &Question,
    answered: impl FnOnce(Option<String>) + 'static,
) {
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(&t("Type to search", &[])));
    search.update_property(&[gtk::accessible::Property::Label(&t("Search", &[]))]);
    let list = filtered(&question.items, &search);
    let view = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .width_request(WIDE)
        .height_request(HIGH)
        .build();
    let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
    column.append(&search);
    column.append(&view);
    let window = dialog::window(parent, &question.text, &column);
    let answer = dialog::once(&window, answered);
    let (items, closes) = (question.items.clone(), window.downgrade());
    list.connect_row_activated(move |_, row| {
        let item = usize::try_from(row.index())
            .ok()
            .and_then(|at| items.get(at));
        answer(item.cloned());
        if let Some(window) = closes.upgrade() {
            window.close();
        }
    });
    let chosen = list.clone();
    search.connect_activate(move |_| {
        if let Some(row) = chosen.selected_row() {
            row.activate();
        }
    });
    let typed = search.clone();
    dialog::keys(&window).connect_key_pressed(move |_, key, _, _| {
        let typing = typed.has_focus() || typed.focus_child().is_some();
        let down = typing && key == gdk::Key::Down;
        glib::Propagation::from(down && list.child_focus(gtk::DirectionType::Down))
    });
    dialog::closes_on(&window, &[gdk::Key::Escape]);
    search.set_key_capture_widget(Some(&window));
    GtkWindowExt::set_focus(&window, Some(&search));
    window.present();
}
