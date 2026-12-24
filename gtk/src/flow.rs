use solanum_common::look::gtk;
use solanum_common::look::gtk::glib;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::subclass::prelude::*;

use crate::find::children;

pub const WIDE: i32 = 224;
const LEAST: i32 = 168;
const GAP: i32 = 8;
const MOST: i32 = 3;
const DOTS: i32 = 96 * 1024;

mod imp {
    use std::cell::Cell;

    use solanum_common::look::gtk;
    use solanum_common::look::gtk::prelude::*;
    use solanum_common::look::gtk::subclass::prelude::*;
    use solanum_common::look::gtk::{gdk, glib};

    use super::{GAP, LEAST, MOST, WIDE, fitted, grown, lines};

    #[derive(Default)]
    pub struct Flow {
        pub(super) across: Cell<usize>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Flow {
        const NAME: &'static str = "SettingsFlow";
        type Type = super::Flow;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for Flow {}

    impl LayoutManagerImpl for Flow {
        fn request_mode(&self, _: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(
            &self,
            shelf: &gtk::Widget,
            way: gtk::Orientation,
            size: i32,
        ) -> (i32, i32, i32, i32) {
            if way == gtk::Orientation::Horizontal {
                let usual = MOST * (grown(shelf, WIDE) + GAP) - GAP;
                return (LEAST, usual, -1, -1);
            }
            let (across, wide) = fitted(shelf, size);
            let tall = lines(shelf, across, wide).into_iter();
            let high = tall.map(|(_, high)| high + GAP).sum::<i32>();
            let high = (high - GAP).max(0);
            (high, high, -1, -1)
        }

        fn allocate(&self, shelf: &gtk::Widget, width: i32, _: i32, _: i32) {
            let (across, wide) = fitted(shelf, width);
            let mirrored = shelf.direction() == gtk::TextDirection::Rtl;
            self.across.set(across);
            let mut top = 0;
            for (tiles, high) in lines(shelf, across, wide) {
                for (at, tile) in (0..).zip(&tiles) {
                    let left = at * (wide + GAP);
                    let left = if mirrored { width - left - wide } else { left };
                    let place = gdk::Rectangle::new(left, top, wide, high);
                    tile.size_allocate(&place, -1);
                }
                top += high + GAP;
            }
        }
    }
}

glib::wrapper! {
    pub struct Flow(ObjectSubclass<imp::Flow>) @extends gtk::LayoutManager;
}

pub fn grown(widget: &impl IsA<gtk::Widget>, size: i32) -> i32 {
    let dots = widget.settings().gtk_xft_dpi().max(DOTS);
    (f64::from(size) * f64::from(dots) / f64::from(DOTS)).round() as i32
}

fn fitted(shelf: &gtk::Widget, width: i32) -> (usize, i32) {
    let (least, wide) = (grown(shelf, LEAST), grown(shelf, WIDE));
    let room = match width < 0 {
        true => MOST * (wide + GAP),
        false => width + GAP,
    };
    let across = (room / (least + GAP)).clamp(1, MOST);
    (across as usize, (room / across - GAP).min(wide))
}

fn lines(shelf: &gtk::Widget, across: usize, wide: i32) -> Vec<(Vec<gtk::Widget>, i32)> {
    let tiles: Vec<gtk::Widget> = children(shelf).filter(WidgetExt::should_layout).collect();
    let high = |tile: &gtk::Widget| tile.measure(gtk::Orientation::Vertical, wide).1;
    tiles
        .chunks(across)
        .map(|line| (line.to_vec(), line.iter().map(high).max().unwrap_or(0)))
        .collect()
}

impl Default for Flow {
    fn default() -> Flow {
        glib::Object::new()
    }
}

impl Flow {
    pub fn across(&self) -> usize {
        self.imp().across.get().max(1)
    }
}
