use ratatui::text::{Line as Drawn, Span};
use settings_core::job::Key;

use super::entry::{Entry, Line, Spot, drawn};
use super::text::{bold, cut, dim, flip, pad, tag, wide, wrap};

const LEAST: usize = 10;
const GUTTER: usize = 2;
const STEP: usize = 2;

pub struct Sight {
    pub lines: Vec<Drawn<'static>>,
    pub cursor: Option<(usize, usize)>,
}

#[derive(Default)]
pub struct List {
    lines: Vec<Line>,
    pub spot: Option<Spot>,
    at: usize,
    top: usize,
    moved: bool,
    pub seen: Vec<Spot>,
}

fn indent(entry: &Entry) -> usize {
    if entry.inside { STEP } else { 0 }
}

fn first(entry: &Entry, current: bool, held: bool, width: usize) -> Drawn<'static> {
    let start = " ".repeat(indent(entry));
    let room = width.saturating_sub(GUTTER + 1 + start.len());
    let value = cut(&entry.value, room * 3 / 5);
    let gap = if value.is_empty() { 0 } else { 2 };
    let mut words = String::new();
    if !entry.now.is_empty() {
        words = format!("  {}", entry.now);
    }
    if let Some(status) = entry.status {
        words = format!("{words}  {}", tag(status));
    }
    let left = room.saturating_sub(wide(&value) + gap);
    let words = cut(&words, left.saturating_sub(LEAST));
    let name = cut(&entry.label, left.saturating_sub(wide(&words)));
    let spare = left.saturating_sub(wide(&name) + wide(&words) + 2);
    let detail = match spare >= LEAST && !entry.detail.is_empty() {
        true => format!("  {}", cut(&entry.detail, spare)),
        false => String::new(),
    };
    let used = wide(&name) + wide(&words) + wide(&detail) + wide(&value);
    let blank = " ".repeat(room.saturating_sub(used));
    let cursor = if current { ">" } else { " " };
    if current && held && entry.acts {
        let text = format!(" {start}{name}{words}{detail}{blank}{value} ");
        return Drawn::from(vec![Span::raw(cursor), flip(text)]);
    }
    let name = if current { bold(name) } else { Span::raw(name) };
    Drawn::from(vec![
        Span::raw(format!("{cursor} {start}")),
        name,
        Span::raw(words),
        dim(detail),
        Span::raw(format!("{blank}{value}")),
    ])
}

fn below(entry: &Entry, width: usize, room: usize) -> Vec<Drawn<'static>> {
    let start = " ".repeat(GUTTER + STEP + indent(entry));
    let across = width.saturating_sub(start.len());
    let mut lines: Vec<String> = Vec::new();
    for line in &entry.under {
        lines.extend(wrap(line, across));
    }
    if !entry.graph.is_empty() {
        lines.extend(drawn(&entry.graph, across));
    }
    let skipped = match entry.spot {
        Spot::Run(_) => (lines.len() + 1).saturating_sub(room),
        Spot::At(_) => 0,
    };
    let lines = lines.into_iter().skip(skipped);
    lines
        .map(|line| Drawn::from(format!("{start}{line}")))
        .collect()
}

impl List {
    fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.lines.iter().filter_map(|line| match line {
            Line::Entry(entry) => Some(entry.as_ref()),
            Line::Heading(_) => None,
        })
    }

    pub fn has(&self, spot: &Spot) -> bool {
        self.entries().any(|entry| entry.spot == *spot)
    }

    pub fn first_of(&self, list: &str) -> Option<Spot> {
        let own = |entry: &&Entry| match &entry.spot {
            Spot::At(Key::Item(name, _)) => name == list,
            _ => false,
        };
        self.entries().find(own).map(|entry| entry.spot.clone())
    }

    pub fn fill(&mut self, lines: Vec<Line>) {
        self.lines = lines;
        let count = self.entries().count();
        let spot = self.spot.as_ref();
        let same = self.entries().position(|entry| Some(&entry.spot) == spot);
        let same = same.unwrap_or(self.at.min(count.saturating_sub(1)));
        self.go(if self.moved { same } else { 0 });
    }

    fn go(&mut self, at: usize) {
        self.at = at;
        let spot = self.entries().nth(at).map(|entry| entry.spot.clone());
        self.spot = spot;
    }

    pub fn reach(&mut self, spot: Option<Spot>) {
        let at = self
            .entries()
            .position(|entry| Some(&entry.spot) == spot.as_ref());
        if let Some(at) = at {
            self.moved = true;
            self.go(at);
        }
    }

    pub fn start(&mut self) {
        self.top = 0;
        self.at = 0;
        self.spot = None;
        self.moved = false;
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entries().nth(self.at)
    }

    pub fn step(&mut self, by: isize) {
        self.moved = true;
        let last = self.entries().count().saturating_sub(1);
        self.go(self.at.saturating_add_signed(by).min(last));
    }

    pub fn place(&self) -> (usize, usize) {
        (self.at + 1, self.entries().count())
    }

    pub fn draw(&mut self, held: bool, width: usize, room: usize) -> Sight {
        let (mut lines, mut owners) = (Vec::new(), Vec::new());
        let (mut at, mut chosen) = (0, 0..0);
        for line in &self.lines {
            let before = lines.len();
            match line {
                Line::Heading(text) => {
                    if before > 0 {
                        lines.push(Drawn::default());
                    }
                    if !text.is_empty() {
                        lines.push(Drawn::from(bold(cut(text, width))));
                    }
                    owners.resize(lines.len(), None);
                }
                Line::Entry(entry) => {
                    let current = at == self.at;
                    lines.push(first(entry, current, held, width));
                    lines.extend(below(entry, width, room));
                    owners.resize(lines.len(), Some(at));
                    if current {
                        chosen = before..lines.len();
                    }
                    at += 1;
                }
            }
        }
        let head = chosen.start.checked_sub(1);
        let head = head.filter(|head| owners.get(*head) == Some(&None));
        let from = head.unwrap_or(chosen.start);
        self.top = self.top.max(chosen.end.saturating_sub(room));
        self.top = self.top.min(lines.len().saturating_sub(room));
        self.top = match chosen.end - from > room {
            true => self.top.min(chosen.start),
            false => self.top.min(from),
        };
        let seen = owners.iter().skip(self.top).take(room).flatten();
        let spots: Vec<Spot> = self.entries().map(|entry| entry.spot.clone()).collect();
        self.seen = seen.filter_map(|at| spots.get(*at).cloned()).collect();
        let column = self.current().map_or(0, |entry| GUTTER + indent(entry));
        let cursor = (!spots.is_empty()).then(|| (column, chosen.start - self.top));
        let lines = lines.into_iter().skip(self.top).take(room).collect();
        Sight { lines, cursor }
    }
}

pub fn head(title: String, place: &str, width: usize) -> Drawn<'static> {
    let title = pad(&title, width.saturating_sub(wide(place) + 1));
    Drawn::from(vec![bold(title), Span::raw(" "), dim(place.to_string())])
}
