use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use settings_core::picture;
use solanum_common::look::gtk::gdk_pixbuf::{InterpType, Pixbuf};
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, gio, glib, graphene, gsk};

const HANDS: usize = 2;

thread_local! {
    static WAITING: RefCell<VecDeque<Wanted>> = const { RefCell::new(VecDeque::new()) };
    static WORKING: Cell<usize> = const { Cell::new(0) };
}

type Place = Rc<RefCell<PathBuf>>;

struct Wanted {
    picture: glib::WeakRef<gtk::Picture>,
    path: Place,
    size: [i32; 2],
}

pub struct Print {
    pub widget: gtk::Picture,
    path: Place,
    size: [i32; 2],
}

fn covering([wide, high]: [i32; 2], [width, height]: [i32; 2]) -> f64 {
    let part = |all: i32, own: i32| f64::from(all) / f64::from(own.max(1));
    part(wide, width).max(part(high, height))
}

fn scaled(length: i32, scale: f64, least: i32) -> i32 {
    ((f64::from(length) * scale).round() as i32).max(least)
}

fn rough(path: &Path, size: [i32; 2]) -> Option<Pixbuf> {
    let (_, width, height) = Pixbuf::file_info(path)?;
    let scale = covering(size, [width, height]).max(covering(size, [height, width]));
    let [across, down] = [width, height].map(|length| scaled(length, scale.min(1.0), 1));
    let rough = Pixbuf::from_file_at_scale(path, across, down, false).ok()?;
    Some(rough.apply_embedded_orientation().unwrap_or(rough))
}

fn small(path: &Path, [wide, high]: [i32; 2]) -> Option<gdk::Texture> {
    let whole = rough(path, [wide, high])?;
    let scale = covering([wide, high], [whole.width(), whole.height()]);
    let (width, height) = (
        scaled(whole.width(), scale, wide),
        scaled(whole.height(), scale, high),
    );
    let whole = whole.scale_simple(width, height, InterpType::Bilinear)?;
    let middle = whole.new_subpixbuf((width - wide) / 2, (height - high) / 2, wide, high);
    let cut = middle.copy()?;
    let format = match cut.has_alpha() {
        true => gdk::MemoryFormat::R8g8b8a8,
        false => gdk::MemoryFormat::R8g8b8,
    };
    let stride = usize::try_from(cut.rowstride()).ok()?;
    let bytes = cut.read_pixel_bytes();
    Some(gdk::MemoryTexture::new(wide, high, format, &bytes, stride).upcast())
}

fn other(path: &Path, [wide, high]: [i32; 2]) -> Option<gdk::Texture> {
    let (across, down) = (u32::try_from(wide).ok()?, u32::try_from(high).ok()?);
    let bytes = glib::Bytes::from_owned(picture::cut(path, across, down)?);
    let format = gdk::MemoryFormat::R8g8b8a8;
    let stride = across as usize * 4;
    Some(gdk::MemoryTexture::new(wide, high, format, &bytes, stride).upcast())
}

fn sized(texture: &gdk::Texture, [wide, high]: [i32; 2]) -> Option<gdk::Paintable> {
    let [wide, high] = [wide, high].map(|length| length as f32);
    let place = graphene::Rect::new(0.0, 0.0, wide, high);
    let snapshot = gtk::Snapshot::new();
    snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Trilinear, &place);
    snapshot.to_paintable(Some(&graphene::Size::new(wide, high)))
}

async fn work() {
    while let Some(wanted) = WAITING.with(|waiting| waiting.borrow_mut().pop_front()) {
        let seen = wanted
            .picture
            .upgrade()
            .filter(|picture| picture.is_mapped());
        let bare = seen.filter(|picture| picture.paintable().is_none());
        let Some(fine) = bare.map(|picture| picture.scale_factor()) else {
            continue;
        };
        let (path, size) = (wanted.path.borrow().clone(), wanted.size);
        let (from, whole) = (path.clone(), size.map(|length| length * fine));
        let made = gio::spawn_blocking(move || small(&from, whole).or_else(|| other(&from, whole)));
        let made = made.await.ok().flatten();
        let picture = wanted.picture.upgrade();
        let picture = picture.filter(|_| *wanted.path.borrow() == path);
        if let (Some(texture), Some(picture)) = (made, picture) {
            picture.set_paintable(sized(&texture, size).as_ref());
        }
    }
    WORKING.with(|working| working.set(working.get() - 1));
}

fn want(picture: &gtk::Picture, path: &Place, size: [i32; 2]) {
    if !picture.is_mapped() || path.borrow().as_os_str().is_empty() {
        return;
    }
    let wanted = Wanted {
        picture: picture.downgrade(),
        path: path.clone(),
        size,
    };
    WAITING.with(|waiting| waiting.borrow_mut().push_back(wanted));
    if WORKING.with(|working| working.get()) < HANDS {
        WORKING.with(|working| working.set(working.get() + 1));
        glib::spawn_future_local(work());
    }
}

impl Print {
    pub fn new(wide: i32, high: i32) -> Print {
        let widget = gtk::Picture::builder()
            .width_request(wide)
            .height_request(high)
            .content_fit(gtk::ContentFit::Cover)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        widget.add_css_class("print");
        let (path, size) = (Place::default(), [wide, high]);
        let own = path.clone();
        widget.connect_map(move |picture| want(picture, &own, size));
        let own = path.clone();
        widget.connect_scale_factor_notify(move |picture| {
            picture.set_paintable(gdk::Paintable::NONE);
            want(picture, &own, size);
        });
        Print { widget, path, size }
    }

    pub fn show(&self, path: &Path) {
        if *self.path.borrow() != path {
            self.path.replace(path.to_path_buf());
            self.widget.set_paintable(gdk::Paintable::NONE);
            want(&self.widget, &self.path, self.size);
        }
    }

    pub fn like(&self, other: &Print) {
        self.path.replace(other.path.borrow().clone());
        self.widget.set_paintable(other.widget.paintable().as_ref());
    }
}
