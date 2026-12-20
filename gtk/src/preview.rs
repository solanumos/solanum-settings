use std::cell::RefCell;
use std::path::{Path, PathBuf};

use solanum_common::look;
use solanum_common::look::gtk::gdk_pixbuf::{InterpType, Pixbuf};
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, gio, glib, graphene};

const WIDE: i32 = 96;
const HIGH: i32 = 54;
const FINE: i32 = 2;
const ROUGH: i32 = 512;

pub struct Preview {
    picture: gtk::Picture,
    shown: RefCell<Option<PathBuf>>,
}

fn small(path: &Path) -> Option<gdk::Texture> {
    let rough = Pixbuf::from_file_at_scale(path, ROUGH, ROUGH, true).ok()?;
    let whole = rough.apply_embedded_orientation().unwrap_or(rough);
    let (wide, high) = (WIDE * FINE, HIGH * FINE);
    let across = f64::from(wide) / f64::from(whole.width());
    let down = f64::from(high) / f64::from(whole.height());
    let scale = across.max(down);
    let size = |length: i32, least: i32| ((f64::from(length) * scale).round() as i32).max(least);
    let (width, height) = (size(whole.width(), wide), size(whole.height(), high));
    let scaled = whole.scale_simple(width, height, InterpType::Bilinear)?;
    let middle = scaled.new_subpixbuf((width - wide) / 2, (height - high) / 2, wide, high);
    let cut = middle.copy()?;
    let format = if cut.has_alpha() {
        gdk::MemoryFormat::R8g8b8a8
    } else {
        gdk::MemoryFormat::R8g8b8
    };
    let stride = usize::try_from(cut.rowstride()).ok()?;
    let bytes = cut.read_pixel_bytes();
    Some(gdk::MemoryTexture::new(wide, high, format, &bytes, stride).upcast())
}

fn sized(texture: &gdk::Texture) -> Option<gdk::Paintable> {
    let (wide, high) = (WIDE as f32, HIGH as f32);
    let snapshot = gtk::Snapshot::new();
    snapshot.append_texture(texture, &graphene::Rect::new(0.0, 0.0, wide, high));
    snapshot.to_paintable(Some(&graphene::Size::new(wide, high)))
}

impl Preview {
    pub fn beside(row: &look::Row) -> Preview {
        let picture = gtk::Picture::builder()
            .width_request(WIDE)
            .height_request(HIGH)
            .valign(gtk::Align::Center)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        picture.add_css_class("preview");
        let line = row.child().and_then(|column| column.first_child());
        if let Some(line) = line.and_downcast::<gtk::Box>() {
            line.insert_child_after(&picture, line.first_child().as_ref());
        }
        Preview {
            picture,
            shown: RefCell::default(),
        }
    }

    pub fn show(&self, path: &Path) {
        if self.shown.borrow().as_deref() == Some(path) {
            return;
        }
        let path = path.to_path_buf();
        self.shown.replace(Some(path.clone()));
        let picture = self.picture.downgrade();
        glib::spawn_future_local(async move {
            let made = gio::spawn_blocking(move || small(&path)).await;
            if let (Some(picture), Ok(Some(texture))) = (picture.upgrade(), made) {
                picture.set_paintable(sized(&texture).as_ref());
            }
        });
    }
}
