use std::process::ExitCode;

use serde_json::{Value, json};
use settings_core::row::Row;
use settings_core::{Settings, pages};
use solanum_common::words::t;

use crate::{REFUSED, said};

pub fn known(page: Option<&str>) -> Result<(), ExitCode> {
    match page.filter(|page| pages::find(page).is_none()) {
        Some(page) => Err(said(REFUSED, &t("There's no page %s", &[&page]))),
        None => Ok(()),
    }
}

fn chosen<'a>(all: &'a Settings, page: Option<&str>) -> Result<Vec<&'a Row>, ExitCode> {
    known(page)?;
    let on = |row: &&Row| page.is_none_or(|page| row.page == page);
    Ok(all.rows.iter().filter(on).collect())
}

pub fn plain(all: &Settings, page: Option<&str>) -> Result<ExitCode, ExitCode> {
    let rows = chosen(all, page)?;
    let values = settings_core::values(&rows, None);
    let wide = rows.iter().map(|row| row.name.len()).max().unwrap_or(0);
    for (row, value) in rows.iter().zip(values) {
        let value = value.unwrap_or_default();
        println!("{:wide$}  {value:12}  {}", row.name, row.label);
    }
    Ok(ExitCode::SUCCESS)
}

fn number(number: f64) -> Value {
    match number.fract() == 0.0 && number.abs() < 1e15 {
        true => json!(number as i64),
        false => json!(number),
    }
}

fn one(row: &Row, value: Option<String>) -> Value {
    let choices: Vec<Value> = row
        .options()
        .iter()
        .map(|choice| json!({"value": choice.value, "label": choice.label}))
        .collect();
    json!({
        "name": row.name,
        "page": row.page,
        "section": row.section,
        "label": row.label,
        "help": row.help,
        "keywords": row.keywords,
        "kind": row.kind.word(),
        "whose": row.whose.word(),
        "choices": choices,
        "min": row.min.map(number),
        "max": row.max.map(number),
        "step": row.step.map(number),
        "unit": row.unit,
        "slow": row.slow,
        "when": row.when,
        "events": row.events,
        "from": row.from,
        "value": value,
    })
}

pub fn json(all: &Settings, page: Option<&str>) -> Result<ExitCode, ExitCode> {
    let rows = chosen(all, page)?;
    let values = settings_core::values(&rows, None);
    let listed: Vec<Value> = rows
        .iter()
        .zip(values)
        .map(|(row, value)| one(row, value))
        .collect();
    let shown: Vec<Value> = pages::all()
        .filter(|shown| all.shows(shown.id) && page.is_none_or(|page| page == shown.id))
        .map(|page| json!({"id": page.id, "label": page.label, "group": page.group, "help": page.help}))
        .collect();
    println!("{}", json!({"pages": shown, "rows": listed}));
    Ok(ExitCode::SUCCESS)
}
