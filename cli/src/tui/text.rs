use std::env;
use std::sync::OnceLock;

use ratatui::buffer::Buffer;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use solanum_common::status::Status;
use solanum_common::words::t;

pub const GUTTER: usize = 2;
const CODE: &str = "\u{2060}";
const PLAIN: [(&str, &str); 9] = [
    ("…", "."),
    ("‹", "<"),
    ("›", ">"),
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

fn more() -> &'static str {
    if console() { "..." } else { "…" }
}

pub fn cut(text: &str, room: usize) -> String {
    let text = text.split('\n').next().unwrap_or_default();
    if wide(text) <= room {
        return text.to_string();
    }
    let end = more();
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

pub fn plain(text: &str) -> String {
    match text.matches('`').count() >= 2 {
        true => text.replace('`', ""),
        false => text.to_string(),
    }
}

pub fn told(text: &str, room: usize) -> Vec<Line<'static>> {
    few(text, room, usize::MAX)
}

pub fn few(text: &str, room: usize, most: usize) -> Vec<Line<'static>> {
    let text = match text.matches('`').count() >= 2 {
        true => text.replace('`', CODE),
        false => text.to_string(),
    };
    let mut lines = wrap(&text, room);
    if lines.len() > most {
        let rest = lines.split_off(most.saturating_sub(1)).join(" ");
        lines.push(cut(&rest, room));
    }
    let mut code = false;
    lines
        .into_iter()
        .map(|line| {
            let parts = line.split(CODE).enumerate();
            let spans = parts.map(|(at, part)| {
                code ^= at > 0;
                match code {
                    true => bold(part),
                    false => Span::raw(part.to_string()),
                }
            });
            Line::from(spans.collect::<Vec<_>>())
        })
        .collect()
}

pub fn columns(text: &str, room: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let gap = line.find("  ").unwrap_or(line.len());
        let rest = line[gap..].trim_start();
        let start = &line[..line.len() - rest.len()];
        let blank = " ".repeat(wide(start));
        let rest = told(rest, room.saturating_sub(wide(start)));
        for (at, line) in rest.into_iter().enumerate() {
            let start = match at {
                0 => bold(start),
                _ => Span::raw(blank.clone()),
            };
            let spans = std::iter::once(start).chain(line.spans);
            lines.push(spans.collect());
        }
    }
    lines
}

pub fn slab(text: &str, room: usize) -> Vec<Line<'static>> {
    let lines = wrap(text, room).into_iter();
    lines
        .map(|line| {
            let line = flip(format!(" {} ", pad(&line, room)));
            Line::from(vec![Span::raw(" "), line])
        })
        .collect()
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

#[derive(Clone, Debug, Default)]
pub struct Words(Vec<(String, bool)>);

impl Words {
    pub fn loud(text: &str) -> Words {
        Words(vec![(text.to_string(), false)])
    }

    pub fn quiet(text: &str) -> Words {
        Words(vec![(text.to_string(), true)])
    }

    pub fn framed(open: &str, text: &str, close: &str) -> Words {
        let ends = |end: &str| (end.to_string(), true);
        Words(vec![ends(open), (text.to_string(), false), ends(close)])
    }

    pub fn then(mut self, (text, quiet): (&str, bool)) -> Words {
        match self.0.last_mut().filter(|(_, last)| *last == quiet) {
            Some((last, _)) => last.push_str(text),
            None => self.0.push((text.to_string(), quiet)),
        }
        self
    }

    pub fn then_all(self, other: &Words) -> Words {
        let parts = other.0.iter();
        parts.fold(self, |words, (text, quiet)| words.then((text, *quiet)))
    }

    pub fn beside(mut self, other: Words) -> Words {
        if self.wide() > 0 && other.wide() > 0 {
            self.0.push(("  ".to_string(), true));
        }
        self.0.extend(other.0);
        self
    }

    pub fn wide(&self) -> usize {
        self.0.iter().map(|(text, _)| wide(text)).sum()
    }

    pub fn text(&self) -> String {
        self.0.iter().map(|(text, _)| text.as_str()).collect()
    }

    pub fn cut(&self, room: usize) -> Words {
        let mut words = self.clone();
        let over = words.wide().saturating_sub(room);
        let loud = words.0.iter_mut().filter(|(_, quiet)| !quiet);
        let longest = loud.max_by_key(|(text, _)| wide(text));
        if let Some((text, _)) = longest.filter(|_| over > 0) {
            *text = cut(text, wide(text).saturating_sub(over));
        }
        match words.wide() > room {
            true => Words::loud(&cut(&words.text(), room)),
            false => words,
        }
    }

    pub fn spans(self) -> impl Iterator<Item = Span<'static>> {
        self.0.into_iter().map(|(text, quiet)| match quiet {
            true => dim(text),
            false => Span::raw(text),
        })
    }
}

pub fn phrases(text: &str, room: usize) -> String {
    if wide(text) <= room {
        return text.to_string();
    }
    let room = room.saturating_sub(wide(more()));
    let ends = text.match_indices([',', ';', '.']);
    let ends = ends.filter(|(at, _)| text[at + 1..].starts_with(' '));
    let fits = ends.take_while(|(at, _)| wide(&text[..*at]) <= room);
    let last = fits.last().map(|(at, _)| &text[..at]);
    last.map_or(String::new(), |text| format!("{text}{}", more()))
}

pub fn heading(text: &str, room: usize) -> Line<'static> {
    Line::from(dim(cut(&text.to_uppercase(), room)))
}

pub fn tag(status: Status) -> String {
    let square = match status.square() {
        "▓" => "■",
        square => square,
    };
    format!("{square} {}", status.caps())
}

pub fn told_as(status: Status) -> String {
    match status {
        Status::Running => t("Running", &[]).to_uppercase(),
        Status::NotRun => t("Not yet", &[]).to_uppercase(),
        found => tag(found),
    }
}

pub fn choice(text: &str, on: bool, width: usize) -> Line<'static> {
    let room = width.saturating_sub(GUTTER + 1);
    match on {
        true => Line::from(vec![Span::raw(">"), flip(format!(" {} ", pad(text, room)))]),
        false => Line::from(format!("  {}", cut(text, room))),
    }
}

pub fn inset(line: Line<'static>) -> Line<'static> {
    let mut spans = vec![Span::raw(" ".repeat(GUTTER))];
    spans.extend(line.spans);
    Line::from(spans)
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
