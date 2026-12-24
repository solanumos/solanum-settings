use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use settings_core::Settings;
use settings_core::row::{Choice, Kind, Row};
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::{WINDOW, next, open};

const PICK: &str = "/usr/lib/solanum/pick";
const WIDTH: usize = 60;
const LONGEST: usize = 30;
const QUICK: Duration = Duration::from_millis(40);
const PATIENCE: u64 = 60 * 60;

fn line(row: &Row, value: Option<&str>) -> String {
    let value = match (row.kind, value) {
        (Kind::Button | Kind::Arrange, _) => "›".to_string(),
        (_, Some(value)) => row.shown(value),
        (_, None) => String::new(),
    };
    let value = match value.chars().count() > LONGEST {
        true => value.chars().take(LONGEST - 1).chain(['…']).collect(),
        false => value,
    };
    let room = WIDTH.saturating_sub(value.chars().count() + 2);
    let label: String = row.label.chars().take(room).collect();
    let gap = WIDTH.saturating_sub(label.chars().count() + value.chars().count());
    format!("{label}{}{value}", " ".repeat(gap.max(2)))
}

fn choose(prompt: &str, lines: &[String], at: usize, said: Option<&str>) -> Option<usize> {
    let mut args = vec![
        prompt.to_string(),
        "--index".to_string(),
        format!("--select-index={at}"),
    ];
    if let Some(said) = said {
        args.push(format!("--placeholder={said}"));
    }
    let output = Limit::secs(PATIENCE)
        .feed(lines.join("\n"))
        .capture(PICK, &args)
        .ok()?;
    let picked: usize = output.text().trim().parse().ok()?;
    (output.ok() && picked < lines.len()).then_some(picked)
}

fn ask(prompt: &str, now: Option<&str>) -> Option<String> {
    let mut args = vec![prompt.to_string(), "--lines=0".to_string()];
    if let Some(now) = now {
        args.push(format!("--placeholder={now}"));
    }
    let output = Limit::secs(PATIENCE).capture(PICK, &args).ok()?;
    output.ok().then(|| output.text().trim().to_string())
}

fn prompt(row: &Row) -> String {
    let label = row.label.to_lowercase();
    match (row.kind, row.min, row.max) {
        (Kind::Slider, Some(min), Some(max)) => {
            t("%s, %s to %s %s", &[&label, &min, &max, &row.unit])
                .trim_end()
                .to_string()
        }
        _ => label,
    }
}

fn change(row: &Row, value: Option<String>) -> Result<bool, String> {
    let value = match value {
        Some(value) => Some(value),
        None => settings_core::value(row).ok(),
    };
    let wanted = match row.kind {
        Kind::Toggle => value.as_deref().and_then(|value| next(row, value)),
        Kind::Choice => {
            let choices = row.options();
            let lines: Vec<String> = choices.iter().map(|choice| choice.label.clone()).collect();
            let same = |choice: &Choice| Some(&choice.value) == value.as_ref();
            let now = choices.iter().position(same).unwrap_or(0);
            let picked = choose(&prompt(row), &lines, now, None);
            picked.map(|at| choices[at].value.clone())
        }
        _ => ask(&prompt(row), value.as_deref())
            .filter(|text| !text.is_empty() || row.allows(text).is_ok()),
    };
    let Some(wanted) = wanted else {
        return Ok(false);
    };
    row.allows(&wanted)?;
    settings_core::set(row, &wanted)?;
    Ok(true)
}

fn quick(row: &Row) -> bool {
    match row.kind {
        _ if row.events => false,
        _ if row.terminal => true,
        Kind::Toggle | Kind::Choice | Kind::Slider => true,
        Kind::Text | Kind::Time => !Path::new(WINDOW).exists(),
        Kind::Button | Kind::Note | Kind::Arrange => false,
    }
}

fn press(row: &Row) -> ExitCode {
    match settings_core::press(row) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => crate::said(crate::FAILED, &why),
    }
}

pub fn one(all: &Settings, row: &Row) -> ExitCode {
    match row.kind {
        Kind::Button if !row.events => press(row),
        _ if !quick(row) => open(all, &row.page, Some(&row.name)).unwrap_or_else(|code| code),
        _ => match change(row, None) {
            Ok(_) => ExitCode::SUCCESS,
            Err(why) => crate::said(crate::FAILED, &why),
        },
    }
}

pub fn all(all: &Settings) -> ExitCode {
    let rows = all.rows.iter();
    let offered = |row: &&Row| row.kind != Kind::Note && !row.terminal;
    let listed: Vec<&Row> = rows.filter(offered).collect();
    let mut at = 0;
    let mut said: Option<String> = None;
    loop {
        let values = settings_core::values(&listed, Some(QUICK));
        let value = |name: &str| {
            let found = listed.iter().position(|row| row.name == name)?;
            values[found].clone()
        };
        let shown: Vec<usize> = (0..listed.len())
            .filter(|at| listed[*at].fitting(value))
            .collect();
        let lines: Vec<String> = shown
            .iter()
            .map(|at| line(listed[*at], values[*at].as_deref()))
            .collect();
        let now = shown.iter().position(|each| *each >= at).unwrap_or(0);
        let Some(picked) = choose("settings", &lines, now, said.take().as_deref()) else {
            return ExitCode::SUCCESS;
        };
        at = shown[picked];
        let row = listed[at];
        if row.kind == Kind::Button || !quick(row) {
            return one(all, row);
        }
        if let Err(why) = change(row, values[at].clone()) {
            said = Some(why);
        }
    }
}
