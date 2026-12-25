use solanum_common::words::t;

use crate::desktop;
use crate::entries::{self, Entry};
use crate::job::Call;
use crate::list::{Action, Item};
use crate::mime::{self, Table};
use crate::own::Live;
use crate::question::Asks;
use crate::startup::{self, Start};
use crate::values::YES;
use crate::{software, strong};

const FIND: &str = "find";
const FOLDERS: [&str; 1] = ["inode/directory"];
const MAIL: [&str; 2] = ["x-scheme-handler/mailto", "message/rfc822"];
const PDF: [&str; 1] = ["application/pdf"];
const TEXT: [&str; 2] = ["text/plain", "text/markdown"];
const WEB: [&str; 4] = [
    "x-scheme-handler/https",
    "x-scheme-handler/http",
    "text/html",
    "application/xhtml+xml",
];
const PICTURES: [&str; 9] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/bmp",
    "image/tiff",
    "image/svg+xml",
    "image/avif",
    "image/heif",
];
const VIDEOS: [&str; 7] = [
    "video/mp4",
    "video/x-matroska",
    "video/webm",
    "video/quicktime",
    "video/vnd.avi",
    "video/mpeg",
    "video/ogg",
];
const MUSIC: [&str; 8] = [
    "audio/mpeg",
    "audio/ogg",
    "audio/x-vorbis+ogg",
    "audio/flac",
    "audio/vnd.wave",
    "audio/mp4",
    "audio/aac",
    "audio/x-opus+ogg",
];

type Role = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);

const ROLES: [Role; 8] = [
    (
        "browser",
        "Browser",
        "Links and web pages. Super+B opens it",
        &WEB,
    ),
    ("mail", "Mail", "Mail links and saved mail", &MAIL),
    (
        "files",
        "File manager",
        "Folders; Super+E opens yours in it",
        &FOLDERS,
    ),
    ("editor", "Text editor", "Text files", &TEXT),
    ("pictures", "Pictures", "Pictures and photos", &PICTURES),
    ("videos", "Videos", "Films and clips", &VIDEOS),
    ("music", "Music", "Music and other sound files", &MUSIC),
    ("pdf", "PDF documents", "Papers, books and forms", &PDF),
];

const KINDS: [(&str, &str, &str); 25] = [
    ("text/markdown", "Markdown files", ".md"),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "Word documents",
        ".docx",
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "Excel spreadsheets",
        ".xlsx",
    ),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "PowerPoint presentations",
        ".pptx",
    ),
    (
        "application/vnd.oasis.opendocument.text",
        "OpenDocument texts",
        ".odt",
    ),
    (
        "application/vnd.oasis.opendocument.spreadsheet",
        "OpenDocument spreadsheets",
        ".ods",
    ),
    ("application/epub+zip", "E-books", ".epub"),
    ("image/png", "PNG pictures", ".png"),
    ("image/jpeg", "JPEG photos", ".jpg, .jpeg"),
    ("image/gif", "GIF animations", ".gif"),
    ("image/webp", "WebP pictures", ".webp"),
    ("image/svg+xml", "SVG drawings", ".svg"),
    ("video/mp4", "MP4 videos", ".mp4"),
    ("video/x-matroska", "MKV videos", ".mkv"),
    ("audio/mpeg", "MP3 music", ".mp3"),
    ("audio/flac", "FLAC music", ".flac"),
    ("application/zip", "ZIP archives", ".zip"),
    (
        "application/x-compressed-tar",
        "Compressed tar archives",
        ".tar.gz, .tgz",
    ),
    ("application/x-7z-compressed", "7-Zip archives", ".7z"),
    ("application/vnd.rar", "RAR archives", ".rar"),
    ("application/vnd.efi.iso", "Disk images", ".iso"),
    (
        "application/vnd.debian.binary-package",
        "Debian packages",
        ".deb",
    ),
    ("application/x-bittorrent", "Torrents", ".torrent"),
    ("text/calendar", "Calendar events", ".ics"),
    ("x-scheme-handler/magnet", "Magnet links", "magnet:"),
];

pub const LISTS: &[Live] = &[
    Live {
        name: "apps.defaults",
        here: || true,
        read: roles,
        inside: None,
        act: set_role,
    },
    Live {
        name: "apps.startup",
        here: || true,
        read: || Ok(starts(&startup::all())),
        inside: None,
        act: act_on_start,
    },
    Live {
        name: "apps.strong",
        here: strong::here,
        read: || Ok(strong::chosen().iter().map(card).collect()),
        inside: None,
        act: act_on_card,
    },
    Live {
        name: "apps.kinds",
        here: || true,
        read: kinds,
        inside: None,
        act: |call| set(call.text, &[call.item]),
    },
];

fn roles() -> Result<Vec<Item>, String> {
    let table = Table::read();
    let item = |(id, label, help, kinds): &Role| {
        let able = table.able(kinds[0]);
        let label = t(label, &[]);
        let Some(usual) = table.usual(kinds[0]) else {
            let none = t("None installed", &[]);
            let item = Item::new(id, &label).detail(&t(help, &[])).value(&none);
            return match software::offers(false) {
                true => item.does(Action::new(FIND, &t("Find one", &[]))),
                false => item,
            };
        };
        Item::choice(id, &label, entries::labels(&able), &usual.id).detail(&t(help, &[]))
    };
    Ok(ROLES.iter().map(item).collect())
}

fn set(app: &str, kinds: &[&str]) -> Result<(), String> {
    let table = Table::read();
    let app = table.apps.iter().find(|entry| entry.id == app);
    let app = app.ok_or_else(|| t("That app isn't here any more", &[]))?;
    let able = kinds.iter().enumerate();
    let able = able.filter(|(at, kind)| *at == 0 || table.opens(app, kind));
    let able: Vec<&str> = able.map(|(_, kind)| *kind).collect();
    mime::set(&app.id, &able)
}

fn set_role(call: &Call) -> Result<(), String> {
    if call.action == FIND {
        return desktop::start(software::PROGRAM, &["open", "apps"]);
    }
    let role = ROLES.iter().find(|(id, ..)| *id == call.item);
    set(call.text, role.map_or(&[], |(.., kinds)| kinds))
}

fn kinds() -> Result<Vec<Item>, String> {
    let table = Table::read();
    let item = |(kind, label, ends): &(&str, &str, &str)| {
        let usual = table.usual(kind)?;
        let able = entries::labels(&table.able(kind));
        Some(Item::choice(kind, &t(label, &[]), able, &usual.id).detail(ends))
    };
    Ok(KINDS.iter().filter_map(item).collect())
}

fn starts(starts: &[Start]) -> Vec<Item> {
    let entries: Vec<Entry> = starts.iter().map(|start| start.entry.clone()).collect();
    let start = |id: &str| starts.iter().find(|start| start.entry.id == id);
    let item = |(id, label): (String, String)| {
        let start = start(&id)?;
        let item = Item::toggle(&id, &label, start.on);
        Some(item.detail(start.entry.value("Comment")))
    };
    entries::labels(&entries)
        .into_iter()
        .filter_map(item)
        .collect()
}

pub fn picked(call: &Call, question: &str, entries: &[Entry]) -> Option<String> {
    let labels = entries::labels(entries);
    let words: Vec<&str> = labels.iter().map(|(_, label)| label.as_str()).collect();
    let answer = call.ask(Asks::Sure, question, &words)?;
    let found = labels.iter().find(|(_, label)| *label == answer);
    found.map(|(id, _)| id.clone())
}

fn act_on_start(call: &Call) -> Result<(), String> {
    match call.action {
        "add" => {
            let question = t("Which app starts with the desktop?", &[]);
            let app = picked(call, &question, &startup::others());
            app.map_or(Ok(()), |id| startup::add(&id))
        }
        "remove" => {
            let yours = startup::all().into_iter().filter(|start| start.yours);
            let yours: Vec<Entry> = yours.map(|start| start.entry).collect();
            if yours.is_empty() {
                return Err(t("These came with packages: turn them off instead", &[]));
            }
            let app = picked(call, &t("Which one comes off the list?", &[]), &yours);
            app.map_or(Ok(()), |id| startup::remove(&id))
        }
        _ => startup::turn(call.item, call.text == YES),
    }
}

fn card(entry: &Entry) -> Item {
    let item = Item::new(&entry.id, &entry.name());
    item.does(Action::new("remove", &t("Take it off", &[])))
}

fn act_on_card(call: &Call) -> Result<(), String> {
    if call.action == "remove" {
        return strong::remove(call.item);
    }
    let question = t("Which app runs on the stronger card?", &[]);
    let app = picked(call, &question, &strong::others());
    app.map_or(Ok(()), |id| strong::add(&id))
}
