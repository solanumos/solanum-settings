use std::cell::RefCell;
use std::time::{Duration, Instant};

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::{self, Frame};

use crate::find::reveal_soon;

const SETTLING: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Aim {
    name: RefCell<Option<String>>,
    row: RefCell<Option<(look::Row, Instant)>>,
}

impl Aim {
    pub fn want(&self, name: &str) {
        self.name.replace(Some(name.to_string()));
    }

    pub fn forget(&self) {
        self.name.take();
    }

    pub fn reached(&self, name: &str) -> bool {
        let found = self.name.borrow_mut().take_if(|wanted| wanted == name);
        found.is_some()
    }

    pub fn at(&self, frame: &Frame, row: &look::Row) {
        self.row.replace(Some((row.clone(), Instant::now())));
        frame.go(row);
        reveal_soon(row);
    }

    pub fn grown(&self) {
        let fresh = |(row, at): &(look::Row, Instant)| at.elapsed() < SETTLING && row.is_focus();
        let aimed = self.row.take().filter(fresh);
        if let Some((row, _)) = &aimed {
            reveal_soon(row);
        }
        self.row.replace(aimed);
    }
}
