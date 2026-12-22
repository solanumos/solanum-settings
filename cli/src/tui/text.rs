use std::env;
use std::sync::OnceLock;

use ratatui::buffer::Buffer;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use solanum_common::status::Status;

const PLAIN: [(&str, &str); 7] = [
    ("…", "."),
    ("‘", "'"),
    ("’", "'"),
    ("“", "\""),
    ("”", "\""),
    ("–", "-"),
    ("—", "-"),
];

pub fn console() -> bool {
    static CONSOLE: OnceLock<bool> = OnceLock::new();
    *CONSOLE.get_or_init(|| env::var("TERM").is_ok_and(|term| term == "linux"))
}

pub fn wide(text: &str) -> usize {
    Span::raw(text).width()
}

fn split(text: &str, room: usize) -> (&str, &str) {
    let mut used = 0;
    for (at, letter) in text.char_indices() {
        used += wide(letter.encode_utf8(&mut [0; 4]));
        if used > room {
            return text.split_at(at);
        }
    }
    (text, "")
}

pub fn cut(text: &str, room: usize) -> String {
    let text = text.split('\n').next().unwrap_or_default();
    if wide(text) <= room {
        return text.to_string();
    }
    let end = if console() { "..." } else { "…" };
    let (kept, _) = split(text, room.saturating_sub(wide(end)));
    let (end, _) = split(end, room);
    format!("{}{end}", kept.trim_end())
}

pub fn tail(text: &str, room: usize) -> String {
    let mut kept = text;
    while wide(kept) > room {
        let mut letters = kept.chars();
        letters.next();
        kept = letters.as_str();
    }
    kept.to_string()
}

pub fn pad(text: &str, room: usize) -> String {
    let text = cut(text, room);
    let blank = room.saturating_sub(wide(&text));
    format!("{text}{}", " ".repeat(blank))
}

fn wrap_line(text: &str, room: usize, lines: &mut Vec<String>) {
    let (mut line, mut used) = (String::new(), 0);
    for (at, word) in text.split(' ').enumerate() {
        let size = wide(word);
        if used > 0 && used + 1 + size > room {
            lines.push(std::mem::take(&mut line));
            used = 0;
        } else if at > 0 {
            line.push(' ');
            used += 1;
        }
        line.push_str(word);
        used += size;
        while used > room {
            let (first, rest) = split(&line, room);
            let (first, rest) = (first.to_string(), rest.to_string());
            lines.push(first);
            used = wide(&rest);
            line = rest;
        }
    }
    lines.push(line);
}

pub fn wrap(text: &str, room: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for line in text.lines() {
        wrap_line(line, room.max(2), &mut lines);
    }
    lines
}

pub fn dim(text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), Style::new().add_modifier(Modifier::DIM))
}

pub fn bold(text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), Style::new().add_modifier(Modifier::BOLD))
}

pub fn flip(text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), Style::new().add_modifier(Modifier::REVERSED))
}

pub fn tag(status: Status) -> String {
    let square = match status.square() {
        "▓" => "■",
        square => square,
    };
    format!("{square} {}", status.caps())
}

pub fn choice(text: &str, on: bool, room: usize) -> Line<'static> {
    let text = cut(text, room.saturating_sub(3));
    match on {
        true => Line::from(vec![Span::raw(">"), flip(format!(" {text} "))]),
        false => Line::from(format!("  {text}")),
    }
}

pub fn clean(buffer: &mut Buffer) {
    let fancy = if console() { PLAIN.as_slice() } else { &[] };
    for cell in &mut buffer.content {
        let symbol = cell.symbol();
        let plain = fancy.iter().find(|(fancy, _)| *fancy == symbol);
        let plain = plain.map(|(_, plain)| *plain);
        let control = symbol.chars().any(char::is_control).then_some(" ");
        if let Some(instead) = control.or(plain) {
            cell.set_symbol(instead);
        }
    }
}
