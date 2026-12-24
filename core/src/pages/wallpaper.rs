use std::collections::HashSet;
use std::path::{Path, PathBuf};

use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::here::on_path;
use crate::job::{self, Call};
use crate::list::{Action, Item};
use crate::own::{Live, Own};
use crate::{outside, words};

const PROGRAM: &str = "solanum-background";
const MOST: u64 = 1 << 16;
const PICTURE: &str = "picture";
const DRAWN: &str = "drawn";
const LIVE: &str = "live";
const VIDEO: &str = "video";
const COLOUR: &str = "colour";
const GRADIENT: &str = "gradient";
const ON: &str = "on-";
const FEW: usize = 200;
const VIDEOS: [&str; 5] = ["mp4", "webm", "mkv", "mov", "m4v"];
const SEED: usize = 8;
const STYLES: [&str; 20] = [
    "contours",
    "cubes",
    "tiles",
    "dots",
    "hexagons",
    "triangles",
    "truchet",
    "dither",
    "bauhaus",
    "burst",
    "sky",
    "sea",
    "planet",
    "orbits",
    "aurora",
    "city",
    "rings",
    "layers",
    "sand",
    "bloom",
];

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

pub const LISTS: &[Live] = &[
    Live {
        name: "wallpaper.pictures",
        here: installed,
        read: pictures,
        inside: None,
        act: act_on_picture,
    },
    Live {
        name: "wallpaper.screens",
        here: installed,
        read: || screens().map(|all| all.iter().filter_map(Screen::item).collect()),
        inside: None,
        act: |call| run(&["screen", call.item, "same"]),
    },
    Live {
        name: "wallpaper.videos",
        here: installed,
        read: videos,
        inside: None,
        act: play,
    },
];

struct Screen {
    name: String,
    own: String,
    about: String,
    alone: bool,
}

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
            None => Err(t("The theme has no pictures. Add one of yours first", &[])),
        },
    }
}

fn screens() -> Result<Vec<Screen>, String> {
    let lines = printed("--screens")?;
    let alone = lines.len() < 2;
    let screen = |line: &String| {
        let mut fields = line.split('\t');
        let name = fields.next().filter(|name| !name.is_empty())?;
        let own = fields.next().unwrap_or_default();
        let about = fields.next().unwrap_or_default().split_whitespace();
        let about: Vec<&str> = about.filter(|word| *word != "Unknown").collect();
        Some(Screen {
            name: name.to_string(),
            own: own.to_string(),
            about: about.join(" "),
            alone,
        })
    };
    Ok(lines.iter().filter_map(screen).collect())
}

impl Screen {
    fn item(&self) -> Option<Item> {
        if self.alone && self.own.is_empty() {
            return None;
        }
        let item = Item::new(&self.name, &self.name).detail(&self.about);
        if self.own.is_empty() {
            return Some(item.value(&t("Same as the others", &[])));
        }
        let same = Action::new("same", &t("Same as the others", &[]));
        Some(item.value(&titled(Path::new(&self.own))).does(same))
    }
}

fn titled(file: &Path) -> String {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let bare = stem.trim_start_matches(|letter: char| letter.is_ascii_digit());
    let bare = bare.trim_start_matches(['-', '_', ' ']);
    let bare = if bare.is_empty() { &stem } else { bare };
    words::sentence(&unnumbered(bare).replace(['-', '_'], " "))
}

fn titles(files: &[String]) -> Vec<String> {
    let own: Vec<String> = files.iter().map(|file| titled(Path::new(file))).collect();
    let mut taken: HashSet<String> = own.iter().cloned().collect();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut names = Vec::with_capacity(own.len());
    for title in &own {
        let mut name = title.clone();
        if !seen.insert(title) {
            let mut numbered = (2..).map(|count| format!("{title} {count}"));
            name = numbered.find(|name| !taken.contains(name)).unwrap_or(name);
            taken.insert(name.clone());
        }
        names.push(name);
    }
    names
}

fn unnumbered(name: &str) -> &str {
    let drawn = |(kind, seed): &(&str, &str)| {
        let digits = seed.bytes().all(|byte| byte.is_ascii_hexdigit());
        digits && seed.len() == SEED && STYLES.contains(kind)
    };
    let parted = name.rsplit_once('-').filter(drawn);
    parted.map_or(name, |(kind, _)| kind)
}

fn whose(file: &Path) -> String {
    let yours = paths::yours("backgrounds");
    match file.parent() {
        Some(folder) if folder == yours => t("Yours, for every theme", &[]),
        Some(folder) if folder.starts_with(&yours) => t("Yours, for this theme", &[]),
        _ => t("The theme's", &[]),
    }
}

fn pictures() -> Result<Vec<Item>, String> {
    let (mut listed, yours) = (printed("--list")?, printed("--yours")?);
    let more = yours.iter().filter(|file| !listed.contains(file));
    let more: Vec<String> = more.cloned().collect();
    let first = listed.first().cloned().unwrap_or_default();
    listed.extend(more);
    let shown = match fields().as_slice() {
        [kind, file] if kind == PICTURE => file.clone(),
        [kind] if kind == PICTURE => first,
        _ => String::new(),
    };
    let screens = screens().unwrap_or_default();
    let item = |(file, title): (&String, String)| {
        let path = Path::new(file);
        let mut item = Item::new(file, &title).detail(&whose(path)).picture(path);
        item = match *file == shown {
            true => item.now(&t("Shown", &[])),
            false => item.does(Action::new("show", &t("Show", &[]))),
        };
        if screens.len() > 1 {
            for Screen { name, .. } in &screens {
                let label = t("Show on %s", &[name]);
                item = item.does(Action::new(&format!("{ON}{name}"), &label));
            }
        }
        if yours.contains(file) {
            let question = t("Move %s to the Trash? You can take it back out", &[&title]);
            item = item.does(Action::new("remove", &t("Move to the Trash", &[])).sure(&question));
        }
        item
    };
    let named = listed.iter().zip(titles(&listed)).take(FEW);
    let mut items: Vec<Item> = named.map(item).collect();
    if listed.len() > FEW {
        let folder = words::home(&paths::yours("backgrounds"));
        let more = t("%s more are in %s", &[&(listed.len() - FEW), &folder]);
        items.push(Item::new("more", &more));
    }
    Ok(items)
}

fn act_on_picture(call: &Call) -> Result<(), String> {
    match call.action {
        "next" => run(&["next"]),
        "add" | "add-every" => {
            call.busy(&t("Choosing pictures", &[]));
            let every = call.action == "add-every";
            run(if every { &["add", "--every"] } else { &["add"] })
        }
        "remove" => run(&["remove", call.item]),
        action => match action.strip_prefix(ON) {
            Some(screen) => run(&["screen", screen, call.item]),
            None => run(&[call.item]),
        },
    }
}

fn is_video(path: &Path) -> bool {
    let kind = path.extension().and_then(|kind| kind.to_str());
    let kind = kind.map(str::to_ascii_lowercase).unwrap_or_default();
    VIDEOS.contains(&kind.as_str()) && path.is_file()
}

fn video_folders() -> [PathBuf; 2] {
    let videos = outside::run("xdg-user-dir", &["VIDEOS"]);
    let videos = videos.map(|output| output.text().trim().to_string());
    let videos = videos.ok().filter(|folder| folder.starts_with('/'));
    [
        paths::yours("backgrounds"),
        videos.map_or_else(|| paths::home().join("Videos"), PathBuf::from),
    ]
}

fn videos() -> Result<Vec<Item>, String> {
    let shown = kept(1, VIDEO, "");
    let mut found: Vec<PathBuf> = Vec::new();
    for folder in video_folders() {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut files: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
        files.retain(|path| is_video(path) && !found.contains(path));
        files.sort();
        found.extend(files);
    }
    if !shown.is_empty() && !found.iter().any(|path| path.to_str() == Some(&shown)) {
        found.insert(0, PathBuf::from(&shown));
    }
    let item = |path: PathBuf| {
        let file = path.to_str()?;
        let item = Item::new(file, &titled(&path)).detail(&words::home(&path));
        Some(if file == shown {
            let stop = Action::new("off", &t("Stop", &[]));
            item.now(&t("Playing", &[])).does(stop)
        } else {
            item.does(Action::new("play", &t("Play", &[])))
        })
    };
    Ok(found.into_iter().filter_map(item).collect())
}

fn play(call: &Call) -> Result<(), String> {
    match call.action {
        "off" => run(&["off"]),
        "file" => run(&["video", &words::unfolded(call.text)]),
        _ => run(&["video", call.item]),
    }
}
