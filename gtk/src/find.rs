use std::cell::Cell;
use std::time::{Duration, Instant};

use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, glib};

const MANY: usize = 12;
const SETTLING: Duration = Duration::from_millis(600);

fn children(widget: &gtk::Widget) -> impl Iterator<Item = gtk::Widget> {
    std::iter::successors(widget.first_child(), |child| child.next_sibling())
}

pub fn labels(widget: &impl IsA<gtk::Widget>, act: &impl Fn(&gtk::Label)) {
    let widget = widget.upcast_ref::<gtk::Widget>();
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        act(label);
    }
    for child in children(widget) {
        labels(&child, act);
    }
}

pub fn classed<T: IsA<gtk::Widget>>(widget: &impl IsA<gtk::Widget>, class: &str) -> Option<T> {
    let widget = widget.upcast_ref::<gtk::Widget>();
    let found = widget.downcast_ref::<T>();
    if let Some(found) = found.filter(|found| found.has_css_class(class)) {
        return Some(found.clone());
    }
    children(widget).find_map(|child| classed(&child, class))
}

pub fn first<T: IsA<gtk::Widget>>(widget: &impl IsA<gtk::Widget>) -> Option<T> {
    let widget = widget.upcast_ref::<gtk::Widget>();
    let found = widget.downcast_ref::<T>().cloned();
    found.or_else(|| children(widget).find_map(|child| first(&child)))
}

pub fn search_in_many(row: &look::Row, count: usize) {
    let many = count > MANY;
    let menu = first::<gtk::DropDown>(row).filter(|menu| menu.enables_search() != many);
    let Some(menu) = menu else {
        return;
    };
    let kind = gtk::StringObject::static_type();
    let words = gtk::PropertyExpression::new(kind, gtk::Expression::NONE, "string");
    menu.set_expression(Some(words));
    menu.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    menu.set_enable_search(many);
}

pub fn type_at_once(search: &gtk::SearchEntry) {
    search.connect_changed(|search| {
        let focus = search.root().and_then(|root| root.focus());
        let inside = focus.is_some_and(|focus| focus.is_ancestor(search));
        if !search.text().is_empty() && !inside {
            search.grab_focus();
            search.set_position(-1);
        }
    });
}

fn viewport(row: &look::Row) -> Option<gtk::Viewport> {
    let view = row.ancestor(gtk::Viewport::static_type());
    view.and_downcast::<gtk::Viewport>()
}

fn place(row: &look::Row) -> Option<(f32, f32)> {
    let bounds = row.compute_bounds(&viewport(row)?.child()?)?;
    (row.height() > 0).then(|| (bounds.y(), bounds.height()))
}

pub fn reveal(row: &look::Row) {
    if let Some(view) = viewport(row) {
        view.scroll_to(row, None);
    }
}

pub fn reveal_end(row: &look::Row) {
    let Some((view, (top, height))) = viewport(row).zip(place(row)) else {
        return;
    };
    if let Some(at) = view.vadjustment() {
        let end = f64::from(top + height) - at.page_size();
        at.set_value(at.value().max(end));
    }
}

pub fn reveal_soon(row: &look::Row) {
    let seen = Cell::new(None);
    let until = Instant::now() + SETTLING;
    row.add_tick_callback(move |row, _| {
        let place = place(row);
        if place.is_some() && seen.replace(place) != place {
            reveal(row);
        }
        glib::ControlFlow::from(Instant::now() < until)
    });
}

pub fn focus(row: &look::Row) {
    let view = viewport(row);
    let follow = |follow| {
        view.iter()
            .for_each(|view| view.set_scroll_to_focus(follow))
    };
    follow(false);
    row.grab_focus();
    follow(true);
    reveal_soon(row);
}

pub fn view(frame: &impl IsA<gtk::Widget>) -> Option<gtk::ScrolledWindow> {
    let sections = classed::<gtk::Box>(frame, "sections")?;
    let view = sections.ancestor(gtk::ScrolledWindow::static_type());
    view.and_downcast::<gtk::ScrolledWindow>()
}

fn focused(window: &gtk::ApplicationWindow) -> Option<look::Row> {
    let focus = gtk::prelude::RootExt::focus(window)?;
    focus
        .ancestor(look::Row::static_type())
        .and_downcast::<look::Row>()
}

pub fn keep_in_view(window: &gtk::ApplicationWindow, frame: &impl IsA<gtk::Widget>) {
    let Some(view) = view(frame) else {
        return;
    };
    let window = window.downgrade();
    view.vadjustment().connect_page_size_notify(move |_| {
        let window = window.clone();
        glib::idle_add_local_once(move || {
            if let Some(row) = window.upgrade().and_then(|window| focused(&window)) {
                reveal(&row);
            }
        });
    });
}
