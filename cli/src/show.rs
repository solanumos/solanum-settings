use std::process::ExitCode;

use serde_json::{Value, json};
use settings_core::pages;
use settings_core::row::Row;
use solanum_common::words::t;

use crate::{REFUSED, said};

fn chosen<'a>(rows: &'a [Row], page: Option<&str>) -> Result<Vec<&'a Row>, ExitCode> {
    match page {
        Some(page) if pages::find(page).is_none() => {
            Err(said(REFUSED, &t("There's no page %s", &[&page])))
        }
        Some(page) => Ok(rows.iter().filter(|row| row.page == page).collect()),
        None => Ok(rows.iter().collect()),
    }
}

pub fn plain(rows: &[Row], page: Option<&str>) -> Result<ExitCode, ExitCode> {
    let rows = chosen(rows, page)?;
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
        .choices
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
        "from": row.from,
        "value": value,
    })
}

pub fn json(rows: &[Row], page: Option<&str>) -> Result<ExitCode, ExitCode> {
    let rows = chosen(rows, page)?;
    let values = settings_core::values(&rows, None);
    let listed: Vec<Value> = rows
        .iter()
        .zip(values)
        .map(|(row, value)| one(row, value))
        .collect();
    let shown: Vec<Value> = pages::all()
        .filter(|page| rows.iter().any(|row| row.page == page.id))
        .map(|page| json!({"id": page.id, "label": page.label, "group": page.group, "help": page.help}))
        .collect();
    println!("{}", json!({"pages": shown, "rows": listed}));
    Ok(ExitCode::SUCCESS)
}
