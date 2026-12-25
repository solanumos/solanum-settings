use std::iter::successors;
use std::ops::Range;

use ratatui::text::{Line as Drawn, Span};
use settings_core::job::Key;
use solanum_common::status::Status;
use solanum_common::tui::{MARKS, tag};

use super::entry::{Entry, Kin, Line, Spot, TALL, drawn, shared};
use super::text::{
    GUTTER, Words, bold, cut, dim, flip, heading, inset, phrases, plain, told, told_by, wide, wrap,
};

const LEAST: usize = 10;
const STEP: usize = 2;
const WIDEST: usize = 40;

pub struct Sight {
    pub lines: Vec<Drawn<'static>>,
    pub cursor: Option<(usize, usize)>,
    pub scrolls: bool,
}

#[derive(Default)]
pub struct List {
    lines: Vec<Line>,
    pub spot: Option<Spot>,
    at: usize,
    top: usize,
    landed: bool,
    pub seen: Vec<Spot>,
}

fn indent(entry: &Entry) -> usize {
    if entry.inside { STEP } else { 0 }
}

struct Cells {
    found: Vec<Span<'static>>,
    name: String,
    now: String,
    mark: Vec<Span<'static>>,
    detail: String,
    blank: String,
    value: Words,
}

fn spaced(text: &str) -> String {
    match text.is_empty() {
        true => String::new(),
        false => format!("  {text}"),
    }
}

fn across(spans: &[Span]) -> usize {
    spans.iter().map(Span::width).sum()
}

fn valued(entry: &Entry, all: usize) -> Words {
    let room = all * 3 / 5;
    let press = (entry.needs <= all).then_some(&entry.press);
    let value = entry
        .value
        .clone()
        .beside(press.cloned().unwrap_or_default());
    let short = entry.column.saturating_sub(entry.value.wide());
    let column = Words::loud(&" ".repeat(short)).then_all(&value);
    let bar = |value: Words| Words::loud(&entry.bar).beside(value);
    let mut ways = [bar(column), bar(value.clone())].into_iter();
    let fits = ways.find(|way| way.wide() <= room);
    fits.unwrap_or_else(|| value.cut(room))
}

fn cells(entry: &Entry, room: usize) -> Cells {
    let none = || vec![Span::raw(" ".repeat(MARKS))];
    let found = entry.found.filter(|_| room > 3 * MARKS);
    let found = found.map(|mark| mark.map_or_else(none, |mark| tag(mark, MARKS)));
    let found = found.unwrap_or_default();
    let room = room - across(&found);
    let value = valued(entry, room);
    let gap = if value.wide() > 0 { 2 } else { 0 };
    let left = room.saturating_sub(value.wide() + gap);
    let most = left.saturating_sub(LEAST);
    let mark = entry.status.map(|status| tag(status, 0));
    let mark = mark.map(|mark| [vec![Span::raw("  ")], mark].concat());
    let mark = mark.filter(|mark| across(mark) <= most);
    let mark = mark.unwrap_or_default();
    let taken = across(&mark);
    let now = cut(&spaced(&entry.now), most - taken);
    let taken = taken + wide(&now);
    let name = cut(&entry.label, left - taken);
    let taken = taken + wide(&name);
    let detail = spaced(&phrases(&entry.detail, left.saturating_sub(taken + 2)));
    let blank = room.saturating_sub(taken + wide(&detail) + value.wide());
    Cells {
        found,
        name,
        now,
        mark,
        detail,
        blank: " ".repeat(blank),
        value,
    }
}

fn room(entry: &Entry, width: usize) -> usize {
    width.saturating_sub(GUTTER + 1 + indent(entry))
}

fn first(entry: &Entry, held: bool, width: usize) -> Drawn<'static> {
    let start = " ".repeat(indent(entry));
    let cells = cells(entry, room(entry, width));
    if held && entry.acts {
        let [found, mark] = [&cells.found, &cells.mark].map(|spans| told_by(spans));
        let left = format!("{start}{found}{}{}{mark}", cells.name, cells.now);
        let right = format!("{}{}{}", cells.detail, cells.blank, cells.value.text());
        return Drawn::from(vec![Span::raw(">"), flip(format!(" {left}{right} "))]);
    }
    let cursor = if held { ">" } else { " " };
    let found = entry.found.flatten();
    let quiet = found == Some(Status::NotRun) && entry.value.wide() == 0;
    let name = match (held, entry.kin) {
        (false, Kin::Heading) => dim(cells.name),
        (false, Kin::Row) if quiet => dim(cells.name),
        (false, Kin::Row) => Span::raw(cells.name),
        _ => bold(cells.name),
    };
    let mut spans = vec![Span::raw(format!("{cursor} {start}"))];
    spans.extend(cells.found);
    spans.extend([name, Span::raw(cells.now)]);
    spans.extend(cells.mark);
    spans.extend([dim(cells.detail), Span::raw(cells.blank)]);
    spans.extend(cells.value.spans());
    Drawn::from(spans)
}

fn step(status: Option<Status>, text: &str, across: usize) -> Vec<Drawn<'static>> {
    let Some(status) = status else {
        return told(text, across);
    };
    let mut lines = told(text, across.saturating_sub(MARKS));
    for (at, line) in lines.iter_mut().enumerate() {
        let mark = match at {
            0 => tag(status, MARKS),
            _ => vec![Span::raw(" ".repeat(MARKS))],
        };
        line.spans.splice(0..0, mark);
    }
    lines
}

fn below(entry: &Entry, width: usize, room: usize) -> Vec<Drawn<'static>> {
    let start = " ".repeat(GUTTER + STEP + indent(entry));
    let across = width.saturating_sub(start.len() + 1);
    let mut lines: Vec<Drawn> = Vec::new();
    for (status, text) in &entry.steps {
        lines.extend(step(*status, text, across));
    }
    for line in &entry.under {
        lines.extend(told(line, across));
    }
    for line in &entry.notes {
        let notes = wrap(&plain(line), across).into_iter();
        lines.extend(notes.map(|line| Drawn::from(dim(line))));
    }
    if let Some(part) = entry.share {
        lines.push(Drawn::from(shared(part, across.min(WIDEST))));
    }
    let log = entry.log.iter().map(|line| dim(cut(line, across)));
    lines.extend(log.map(Drawn::from));
    if !entry.graph.is_empty() {
        let graph = drawn(&entry.graph, across).into_iter();
        lines.extend(graph.map(|row| row.spans().collect::<Drawn>()));
    }
    let skipped = match entry.spot {
        Spot::Run(_) => (lines.len() + 1).saturating_sub(room),
        Spot::At(_) => 0,
    };
    for line in &mut lines {
        line.spans.insert(0, Span::raw(start.clone()));
    }
    lines.into_iter().skip(skipped).collect()
}

#[derive(Default)]
struct Laid {
    lines: Vec<Drawn<'static>>,
    owners: Vec<Option<usize>>,
    charts: Vec<Range<usize>>,
    chosen: Range<usize>,
}

impl Laid {
    fn heading(&mut self, text: &str, whose: &str, width: usize) {
        if !self.lines.is_empty() {
            self.lines.push(Drawn::default());
        }
        if !text.is_empty() {
            let room = width.saturating_sub(GUTTER + 1);
            let mut line = heading(text, room);
            line.spans.push(dim(spaced(whose)));
            self.lines.push(inset(line));
        }
        self.owners.resize(self.lines.len(), None);
    }

    fn fact(&mut self, name: &str, value: &str, width: usize) {
        let room = width.saturating_sub(GUTTER + 1 + wide(name));
        for (at, line) in told(value, room.max(LEAST)).into_iter().enumerate() {
            let start = if at == 0 {
                name.to_string()
            } else {
                " ".repeat(wide(name))
            };
            let mut spans = vec![dim(start)];
            spans.extend(line.spans);
            self.lines.push(inset(Drawn::from(spans)));
        }
        self.owners.resize(self.lines.len(), None);
    }

    fn looks(&mut self, text: &str, width: usize) {
        let start = GUTTER + STEP;
        for mut line in step(Some(Status::Running), text, width.saturating_sub(start + 1)) {
            line.spans.insert(0, Span::raw(" ".repeat(start)));
            self.lines.push(line);
        }
        self.owners.resize(self.lines.len(), None);
    }

    fn entry(&mut self, at: usize, entry: &Entry, held: bool, [width, room]: [usize; 2]) {
        self.lines.push(first(entry, held, width));
        self.lines.extend(below(entry, width, room));
        let all = self.lines.len();
        self.owners.resize(all, Some(at));
        if !entry.graph.is_empty() {
            self.charts.push(all - TALL..all);
        }
    }

    fn top(&self, now: usize, room: usize) -> usize {
        let chosen = &self.chosen;
        let mut before = self.owners.iter().take(chosen.start);
        let last = before.rposition(Option::is_some);
        let from = last.map_or(0, |last| (last + 2).min(chosen.start));
        let top = now.max(chosen.end.saturating_sub(room));
        let top = top.min(self.lines.len().saturating_sub(room));
        match chosen.end - from > room {
            true => top.min(chosen.start),
            false => top.min(from),
        }
    }

    fn shown(mut self, top: usize, room: usize) -> Vec<Drawn<'static>> {
        let last = top + room;
        for chart in self.charts {
            let cut = |edge: usize| chart.start < edge && edge < chart.end;
            if cut(top) || cut(last) {
                self.lines[chart].fill(Drawn::default());
            }
        }
        let goes_on = last < self.owners.len();
        let alone = self.owners.iter().take(last).rev();
        let alone = alone.take_while(|owner| goes_on && owner.is_none()).count();
        let shown = self.lines.into_iter().skip(top);
        shown.take(room.saturating_sub(alone)).collect()
    }
}

impl List {
    fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.lines.iter().filter_map(|line| match line {
            Line::Entry(entry) => Some(entry.as_ref()),
            _ => None,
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

    fn first(&self) -> usize {
        let mut head: Option<(usize, &str, bool)> = None;
        for (at, entry) in self.entries().enumerate() {
            let (list, id) = match &entry.spot {
                Spot::At(Key::Item(list, id)) => (list.as_str(), id.as_str()),
                _ => ("", "row"),
            };
            match head {
                Some((place, own, _)) if own != list => return place,
                Some((.., answers)) if answers && entry.found.flatten().is_none() => {}
                None if entry.acts && id.is_empty() => {
                    head = Some((at, list, entry.kin == Kin::Answer));
                }
                _ if entry.acts || entry.waits => return at,
                _ => {}
            }
        }
        head.map_or(0, |(at, ..)| at)
    }

    fn awaits(&self) -> bool {
        let first = self.lines.iter().find(|line| match line {
            Line::Entry(entry) => entry.acts || entry.waits,
            line => matches!(line, Line::Awaited),
        });
        matches!(first, Some(Line::Awaited))
    }

    pub fn holds(&self) -> bool {
        !self.landed && self.spot.is_none() && !self.bare()
    }

    pub fn land(&mut self) {
        self.landed = !self.bare();
        self.go(self.first());
    }

    pub fn fill(&mut self, lines: Vec<Line>, sought: bool, late: bool) {
        self.lines = lines;
        let count = self.entries().count();
        if !self.landed {
            return match sought || self.awaits() && !late {
                true => self.go(count),
                false => self.land(),
            };
        }
        let same = |spot: Spot| self.entries().position(|entry| entry.spot == spot);
        let same = successors(self.spot.clone(), Spot::over).find_map(same);
        self.go(same.unwrap_or(self.at.min(count.saturating_sub(1))));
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
            self.landed = true;
            self.go(at);
        }
    }

    pub fn start(&mut self) {
        self.top = 0;
        self.at = 0;
        self.spot = None;
        self.landed = false;
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entries().nth(self.at)
    }

    pub fn help(&self, width: usize) -> String {
        let Some(entry) = self.current() else {
            return String::new();
        };
        let cells = cells(entry, room(entry, width));
        let told = entry.help == entry.detail && cells.detail.trim_start() == entry.detail;
        let help = if told { "" } else { entry.help.as_str() };
        match (cells.name == entry.label, help) {
            (true, help) => help.to_string(),
            (false, "") => entry.label.clone(),
            (false, help) => format!("{}. {help}", entry.label),
        }
    }

    pub fn step(&mut self, by: isize) {
        let last = self.entries().count().saturating_sub(1);
        self.go(self.at.saturating_add_signed(by).min(last));
    }

    pub fn bare(&self) -> bool {
        self.entries().next().is_none()
    }

    pub fn looks(&self) -> bool {
        self.lines.iter().any(|line| matches!(line, Line::Looks(_)))
    }

    pub fn place(&self) -> Option<(usize, usize)> {
        let count = self.entries().count();
        self.current().map(|_| (self.at + 1, count))
    }

    fn laid(&self, held: bool, width: usize, room: usize) -> Laid {
        let (mut laid, mut at) = (Laid::default(), 0);
        for line in &self.lines {
            let before = laid.lines.len();
            match line {
                Line::Heading(text, whose) => laid.heading(text, whose, width),
                Line::Fact(name, value) => laid.fact(name, value, width),
                Line::Looks(text) => laid.looks(text, width),
                Line::Awaited => {}
                Line::Entry(entry) => {
                    laid.entry(at, entry, held && at == self.at, [width, room]);
                    if at == self.at {
                        laid.chosen = before..laid.lines.len();
                    }
                    at += 1;
                }
            }
        }
        laid
    }

    pub fn draw(&mut self, held: bool, width: usize, room: usize) -> Sight {
        let laid = self.laid(held, width, room);
        let top = laid.top(self.top, room);
        let spots: Vec<Spot> = self.entries().map(|entry| entry.spot.clone()).collect();
        let seen = laid.owners.iter().skip(top).take(room).flatten();
        self.seen = seen.filter_map(|at| spots.get(*at).cloned()).collect();
        self.top = top;
        let column = self.current().map(|entry| GUTTER + indent(entry));
        Sight {
            cursor: column.map(|column| (column, laid.chosen.start - top)),
            scrolls: laid.lines.len() > room,
            lines: laid.shown(top, room),
        }
    }
}
