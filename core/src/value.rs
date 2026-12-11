use solanum_common::words::t;

use crate::row::{Keep, Row};
use crate::{links, live};

pub fn value(row: &Row) -> Result<String, String> {
    match row.keep() {
        Keep::Links => links::value(row),
        _ => Err(t("%s has no value", &[&row.name])),
    }
}

pub fn set(row: &Row, value: &str) -> Result<(), String> {
    row.allows(value)?;
    match row.keep() {
        Keep::Links => links::set(row, value)?,
        _ => return Err(t("%s can't be changed", &[&row.name])),
    }
    live::after(row, value)
}
