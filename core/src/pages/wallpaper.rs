use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::here::on_path;
use crate::own::Own;
use crate::{job, outside};

const PROGRAM: &str = "solanum-background";
const MOST: u64 = 1 << 16;
const PICTURE: &str = "picture";
const DRAWN: &str = "drawn";
const LIVE: &str = "live";
const VIDEO: &str = "video";
const COLOUR: &str = "colour";
const GRADIENT: &str = "gradient";

pub const ROWS: &[Own] = &[
    Own {
        name: "wallpaper.shows",
        here: installed,
        get: || Ok(kept(0, PICTURE, PICTURE)),
        set: show,
        choices: Some(kinds),
    },
    Own {
        name: "wallpaper.drawn",
        here: installed,
        get: || Ok(kept(1, DRAWN, "contours")),
        set: |style| run(&["draw", style]),
        choices: None,
    },
    Own {
        name: "wallpaper.draw-another",
        here: installed,
        get: || Ok(String::new()),
        set: |_| run(&["draw", &kept(1, DRAWN, "contours")]),
        choices: None,
    },
    Own {
        name: "wallpaper.keep",
        here: installed,
        get: || Ok(String::new()),
        set: |_| run(&["keep"]),
        choices: None,
    },
    Own {
        name: "wallpaper.live",
        here: installed,
        get: || Ok(kept(1, LIVE, "burst")),
        set: |kind| match kind {
            "burst" => run(&["logo"]),
            "life" => run(&["life"]),
            style => run(&["live", style]),
        },
        choices: None,
    },
    Own {
        name: "wallpaper.colour",
        here: installed,
        get: || Ok(kept(1, COLOUR, "background")),
        set: |colour| run(&["colour", colour]),
        choices: None,
    },
    Own {
        name: "wallpaper.top",
        here: installed,
        get: || Ok(kept(1, GRADIENT, "background")),
        set: |top| run(&["gradient", top, &kept(2, GRADIENT, "accent")]),
        choices: None,
    },
    Own {
        name: "wallpaper.bottom",
        here: installed,
        get: || Ok(kept(2, GRADIENT, "accent")),
        set: |bottom| run(&["gradient", &kept(1, GRADIENT, "background"), bottom]),
        choices: None,
    },
];

fn installed() -> bool {
    on_path(PROGRAM)
}

fn run(args: &[&str]) -> Result<(), String> {
    let command: Vec<String> = std::iter::once(PROGRAM)
        .chain(args.iter().copied())
        .map(str::to_string)
        .collect();
    job::plain(&command, None)
}

fn printed(what: &str) -> Result<Vec<String>, String> {
    let text = outside::run_within(60, PROGRAM, &[what])?.text();
    Ok(text.lines().map(str::to_string).collect())
}

fn fields() -> Vec<String> {
    let kept = paths::state().join("wallpaper/shown");
    let text = fs::read_text(&kept, MOST).unwrap_or_default();
    let line = text.lines().next().unwrap_or(PICTURE);
    line.split('\t').map(str::to_string).collect()
}

fn kept(at: usize, kind: &str, usual: &str) -> String {
    let mut fields = fields();
    let ours = at == 0 || fields[0] == kind;
    match fields.get_mut(at).filter(|_| ours) {
        Some(field) => std::mem::take(field),
        None => usual.to_string(),
    }
}

fn kinds() -> Vec<(String, String)> {
    let known = [
        (PICTURE, "A picture"),
        (DRAWN, "A drawing"),
        (LIVE, "A moving drawing"),
        (COLOUR, "One colour"),
        (GRADIENT, "Two colours"),
        (VIDEO, "A video"),
    ];
    let now = kept(0, PICTURE, PICTURE);
    let fits = |(kind, _): &(&str, &str)| *kind != VIDEO || now == VIDEO;
    let shown = known.into_iter().filter(fits);
    shown
        .map(|(kind, label)| (kind.to_string(), t(label, &[])))
        .collect()
}

fn show(kind: &str) -> Result<(), String> {
    match kind {
        DRAWN => run(&["draw"]),
        LIVE => run(&["logo"]),
        COLOUR | GRADIENT => run(&[kind]),
        VIDEO => Ok(()),
        _ => match printed("--list")?.first() {
            Some(first) => run(&[first]),
            None => Err(t("The theme has no pictures; add some of yours below", &[])),
        },
    }
}
