use std::io;

use solanum_common::sway::{Output, Sway};
use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::desktop;
use crate::units;

const FILE: &str = "desktop/kanshi";
const UNIT: &str = "solanum-screens.service";
const MOST: u64 = 1 << 20;
const JOINED: &str = " + ";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub screens: Vec<String>,
    pub sizes: Vec<String>,
    from: usize,
    to: usize,
}

fn words(line: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut letters = line.chars();
    while let Some(letter) = letters.next() {
        match (letter, quote) {
            ('\\', None | Some('"')) => word.get_or_insert_default().extend(letters.next()),
            (mark, Some(open)) if mark == open => quote = None,
            (other, Some(_)) => word.get_or_insert_default().push(other),
            ('"' | '\'', None) => {
                quote = Some(letter);
                word.get_or_insert_default();
            }
            ('#', None) if word.is_none() && found.is_empty() => break,
            (blank, None) if blank.is_whitespace() => found.extend(word.take()),
            (other, None) => word.get_or_insert_default().push(other),
        }
    }
    found.extend(word);
    found
}

fn after<'a>(words: &'a [String], name: &str) -> Option<&'a str> {
    let at = words.iter().position(|word| word == name)?;
    words[at + 1..]
        .iter()
        .map(String::as_str)
        .find(|word| *word != "--custom")
}

fn size(words: &[String]) -> Option<String> {
    let mode = after(words, "mode")?;
    let mode = mode.split('@').next()?.replace('x', "×");
    let scale = after(words, "scale").and_then(|scale| scale.parse::<f64>().ok());
    Some(match scale {
        Some(scale) if scale != 1.0 => {
            let percent = (scale * 100.0).round();
            t("%s at %s%%", &[&mode, &percent])
        }
        _ => mode,
    })
}

fn profiles(text: &str) -> Result<Vec<Profile>, String> {
    let mut found = Vec::new();
    let mut open: Option<Profile> = None;
    let mut depth = 0usize;
    let mut begun = 0;
    for (at, line) in text.lines().enumerate() {
        let words = words(line);
        let Some(first) = words.first().map(String::as_str) else {
            continue;
        };
        if depth == 0 && first == "profile" {
            open = Some(Profile {
                from: at,
                ..Profile::default()
            });
        }
        if let (1, "output", Some(profile), Some(screen)) = (depth, first, &mut open, words.get(1))
        {
            profile.screens.push(screen.clone());
            profile.sizes.extend(size(&words));
        }
        if first == "}" {
            depth = depth.saturating_sub(1);
            if let (0, Some(mut profile)) = (depth, open.take_if(|_| depth == 0)) {
                profile.to = at;
                found.push(profile);
            }
        } else if line.trim_end().ends_with('{') {
            if depth == 0 {
                begun = at + 1;
            }
            depth += 1;
        }
    }
    if depth > 0 {
        let words = "%s can't be read: the { in line %d has no }";
        return Err(t(words, &[&paths::yours(FILE).display(), &begun]));
    }
    Ok(found)
}

impl Profile {
    pub fn id(&self) -> String {
        id(&self.screens)
    }
}

fn id(screens: &[String]) -> String {
    let mut screens = screens.to_vec();
    screens.sort();
    screens.join(JOINED)
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn full(output: &Output) -> String {
    let parts = [&output.make, &output.model, &output.serial];
    parts.map(|part| part.replace('\n', " ")).join(" ")
}

fn named(output: &Output, all: &[Output]) -> String {
    let name = full(output);
    let twins = all.iter().filter(|other| full(other) == name).count();
    if twins > 1 || output.model == "Unknown" {
        output.name.clone()
    } else {
        name
    }
}

fn decimal(number: f64) -> String {
    let text = format!("{number:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn line(output: &Output, name: &str) -> String {
    let name = quoted(name);
    let Some(mode) = output.current_mode.as_ref().filter(|_| output.active) else {
        return format!("\toutput {name} disable");
    };
    let known = output.modes.iter().any(|other| {
        (other.width, other.height, other.refresh) == (mode.width, mode.height, mode.refresh)
    });
    let custom = if known { "" } else { "--custom " };
    let rate = match mode.refresh {
        0 => String::new(),
        refresh => format!("@{}Hz", decimal(f64::from(refresh) / 1000.0)),
    };
    let scale = output.scale.filter(|scale| *scale > 0.0).unwrap_or(1.0);
    format!(
        "\toutput {name} enable mode {custom}{}x{}{rate} position {},{} scale {} transform {}",
        mode.width,
        mode.height,
        output.rect.x,
        output.rect.y,
        decimal(scale),
        output.transform.as_deref().unwrap_or("normal"),
    )
}

fn connected() -> Result<Vec<Output>, String> {
    let outputs = Sway::connect().and_then(|mut sway| sway.outputs());
    outputs.map_err(|error| desktop::unreached(&error))
}

fn names(outputs: &[Output]) -> Vec<String> {
    let name = |output| named(output, outputs);
    outputs.iter().map(name).collect()
}

fn text() -> Result<String, String> {
    let path = paths::yours(FILE);
    match fs::read_text(&path, MOST) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        read => read.map_err(|error| t("%s can't be read: %s", &[&path.display(), &error])),
    }
}

fn without(text: &str, id: &str) -> Result<Vec<String>, String> {
    let gone = profiles(text)?;
    let gone: Vec<&Profile> = gone.iter().filter(|profile| profile.id() == id).collect();
    let kept = text.lines().enumerate().filter(|(at, _)| {
        !gone
            .iter()
            .any(|profile| (profile.from..=profile.to).contains(at))
    });
    Ok(kept.map(|(_, line)| line.to_string()).collect())
}

fn write(lines: &[String]) -> Result<(), String> {
    let path = paths::yours(FILE);
    let failed = |error: io::Error| t("%s couldn't be changed: %s", &[&path.display(), &error]);
    if lines.iter().all(|line| line.trim().is_empty()) {
        return match std::fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failed(error)),
            _ => units::stop(UNIT),
        };
    }
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    let text = lines.join("\n") + "\n";
    folder
        .and_then(|()| fs::write(&path, text.as_bytes()))
        .map_err(failed)?;
    units::restart(UNIT)
}

pub fn kept() -> Result<Vec<Profile>, String> {
    profiles(&text()?)
}

pub fn now() -> Result<String, String> {
    connected().map(|outputs| id(&names(&outputs)))
}

pub fn keep() -> Result<(), String> {
    let outputs = connected()?;
    let names = names(&outputs);
    let id = id(&names);
    let mut lines = without(&text()?, &id)?;
    lines.push(format!("profile {} {{", quoted(&id)));
    let screens = outputs.iter().zip(&names);
    lines.extend(screens.map(|(output, name)| line(output, name)));
    lines.push("}".to_string());
    write(&lines)
}

pub fn forget(id: &str) -> Result<(), String> {
    write(&without(&text()?, id)?)
}
