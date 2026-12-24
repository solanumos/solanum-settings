use solanum_common::look;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{gdk, glib};

use crate::find::{children, classed};

const GAP: i32 = 8;
const TOP: i32 = 6;

mod imp {
    use solanum_common::look::gtk;
    use solanum_common::look::gtk::glib;
    use solanum_common::look::gtk::prelude::*;
    use solanum_common::look::gtk::subclass::prelude::*;

    use super::laid;

    #[derive(Default)]
    pub struct Wrap;

    #[glib::object_subclass]
    impl ObjectSubclass for Wrap {
        const NAME: &'static str = "SettingsWrap";
        type Type = super::Wrap;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for Wrap {}

    impl LayoutManagerImpl for Wrap {
        fn request_mode(&self, _: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(
            &self,
            strip: &gtk::Widget,
            way: gtk::Orientation,
            size: i32,
        ) -> (i32, i32, i32, i32) {
            let places = laid(strip, if size < 0 { i32::MAX } else { size });
            let places = places.iter().map(|(_, place)| place);
            if way == gtk::Orientation::Vertical {
                let ends = places.map(|place| place.y() + place.height());
                let high = ends.max().unwrap_or(0);
                return (high, high, -1, -1);
            }
            let least = places.clone().map(|place| place.width()).max();
            let usual = places.map(|place| place.x() + place.width()).max();
            (least.unwrap_or(0), usual.unwrap_or(0), -1, -1)
        }

        fn allocate(&self, strip: &gtk::Widget, width: i32, _: i32, _: i32) {
            let mirrored = strip.direction() == gtk::TextDirection::Rtl;
            for (chip, mut place) in laid(strip, width) {
                if mirrored {
                    place.set_x(width - place.x() - place.width());
                }
                chip.size_allocate(&place, -1);
            }
        }
    }
}

glib::wrapper! {
    pub struct Wrap(ObjectSubclass<imp::Wrap>) @extends gtk::LayoutManager;
}

fn laid(strip: &gtk::Widget, width: i32) -> Vec<(gtk::Widget, gdk::Rectangle)> {
    let (mut left, mut top, mut high) = (0, 0, 0);
    let mut places = Vec::new();
    for chip in children(strip).filter(WidgetExt::should_layout) {
        let wide = chip.measure(gtk::Orientation::Horizontal, -1).1.min(width);
        let tall = chip.measure(gtk::Orientation::Vertical, wide).1;
        if left > 0 && left + wide > width {
            (left, top, high) = (0, top + high + GAP, 0);
        }
        places.push((chip, gdk::Rectangle::new(left, top, wide, tall)));
        left += wide + GAP;
        high = high.max(tall);
    }
    places
}

pub fn contain(row: &look::Row) {
    let lines = classed::<gtk::Box>(row, "lines");
    for line in lines.iter().flat_map(|lines| children(lines.upcast_ref())) {
        if let Some((heading, strip)) = line.first_child().zip(line.last_child()) {
            heading.set_valign(gtk::Align::Start);
            heading.set_margin_top(TOP);
            strip.set_hexpand(true);
            strip.set_layout_manager(Some(glib::Object::new::<Wrap>()));
        }
    }
}
