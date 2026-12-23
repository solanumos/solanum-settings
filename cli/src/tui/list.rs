use std::ops::Range;

use ratatui::text::{Line as Drawn, Span};
use settings_core::job::Key;
use solanum_common::status::Status;

use super::entry::{Entry, Kin, Line, Spot, TALL, drawn, shared};
use super::text::{
    GUTTER, Words, bold, cut, dim, flip, heading, inset, pad, phrases, plain, tag, told, told_as,
    wide, wrap,
};

const LEAST: usize = 10;
const MARK: usize = 8;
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
    moved: bool,
    pub seen: Vec<Spot>,
}

fn indent(entry: &Entry) -> usize {
    if entry.inside { STEP } else { 0 }
}

struct Cells {
    found: String,
    name: String,
    now: String,
    mark: String,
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

fn marked(mark: &str, fails: bool) -> Vec<Span<'static>> {
    let word = mark.trim_start().split_once(' ').map(|(_, word)| word);
    let Some(word) = word.filter(|_| fails) else {
        return vec![Span::raw(mark.to_string())];
    };
    let (start, end) = (mark.len() - word.len(), word.trim_end());
    vec![
        Span::raw(mark[..start].to_string()),
        flip(end),
        Span::raw(" ".repeat(word.len() - end.len())),
    ]
}

fn beside(entry: &Entry, room: usize) -> String {
    match entry.sentence && wide(&entry.detail) > room {
        true => String::new(),
        false => phrases(&entry.detail, room),
    }
}

fn valued(entry: &Entry, room: usize) -> Words {
    let value = entry.value.clone().beside(entry.press.clone());
    let short = entry.column.saturating_sub(entry.value.wide());
    let column = Words::loud(&" ".repeat(short)).then_all(&value);
    let bar = |value: Words| Words::loud(&entry.bar).beside(value);
    let mut ways = [bar(column), bar(value.clone())].into_iter();
    let fits = ways.find(|way| way.wide() <= room);
    fits.unwrap_or_else(|| value.cut(room))
}

fn cells(entry: &Entry, room: usize) -> Cells {
    let found = entry.found.filter(|_| room > 3 * MARK);
    let found = found.map(|mark| pad(&mark.map_or(String::new(), told_as), MARK));
    let found = found.unwrap_or_default();
    let room = room - wide(&found);
    let value = valued(entry, room * 3 / 5);
    let gap = if value.wide() > 0 { 2 } else { 0 };
    let left = room.saturating_sub(value.wide() + gap);
    let most = left.saturating_sub(LEAST);
    let mark = entry.status.map_or(String::new(), told_as);
    let mark = Some(mark).filter(|mark| wide(mark) + 2 <= most);
    let mark = mark.unwrap_or_default();
    let taken = wide(&spaced(&mark));
    let now = cut(&spaced(&entry.now), most - taken);
    let taken = taken + wide(&now);
    let name = cut(&entry.label, left - taken);
    let taken = taken + wide(&name);
    let detail = spaced(&beside(entry, left.saturating_sub(taken + 2)));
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
        let left = format!("{start}{}{}{}", cells.found, cells.name, cells.now);
        let left = left + &spaced(&cells.mark);
        let right = format!("{}{}{}", cells.detail, cells.blank, cells.value.text());
        return Drawn::from(vec![Span::raw(">"), flip(format!(" {left}{right} "))]);
    }
    let cursor = if held { ">" } else { " " };
    let name = match (held, entry.kin) {
        (false, Kin::Heading) => dim(cells.name),
        (false, Kin::Row) => Span::raw(cells.name),
        _ => bold(cells.name),
    };
    let mut spans = vec![Span::raw(format!("{cursor} {start}"))];
    let failed = entry.found.flatten() == Some(Status::Fail);
    spans.extend(marked(&cells.found, failed));
    spans.extend([name, Span::raw(cells.now)]);
    let fails = entry.status == Some(Status::Fail);
    spans.extend(marked(&spaced(&cells.mark), fails));
    spans.extend([dim(cells.detail), Span::raw(cells.blank)]);
    spans.extend(cells.value.spans());
    Drawn::from(spans)
}

fn step(status: Option<Status>, text: &str, across: usize) -> Vec<Drawn<'static>> {
    let Some(status) = status else {
        return told(text, across);
    };
    let mut lines = told(text, across.saturating_sub(MARK));
    for (at, line) in lines.iter_mut().enumerate() {
        let mark = if at == 0 { tag(status) } else { String::new() };
        let mark = marked(&pad(&mark, MARK), status == Status::Fail);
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
            Line::Heading(..) | Line::Fact(..) => None,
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

    pub fn settle(&mut self) {
        self.moved |= self.spot.is_some();
    }

    pub fn fill(&mut self, lines: Vec<Line>) {
        self.lines = lines;
        let count = self.entries().count();
        let spot = self.spot.as_ref();
        let same = self.entries().position(|entry| Some(&entry.spot) == spot);
        let same = same.unwrap_or(self.at.min(count.saturating_sub(1)));
        let first = self.entries().position(|entry| entry.acts || entry.waits);
        self.go(if self.moved { same } else { first.unwrap_or(0) });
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
        self.moved = true;
        let last = self.entries().count().saturating_sub(1);
        self.go(self.at.saturating_add_signed(by).min(last));
    }

    pub fn place(&self) -> (usize, usize) {
        (self.at + 1, self.entries().count())
    }

    fn laid(&self, held: bool, width: usize, room: usize) -> Laid {
        let (mut laid, mut at) = (Laid::default(), 0);
        for line in &self.lines {
            let before = laid.lines.len();
            match line {
                Line::Heading(text, whose) => laid.heading(text, whose, width),
                Line::Fact(name, value) => laid.fact(name, value, width),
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
        let column = self.current().map_or(0, |entry| GUTTER + indent(entry));
        Sight {
            cursor: (!spots.is_empty()).then(|| (column, laid.chosen.start - top)),
            scrolls: laid.lines.len() > room,
            lines: laid.shown(top, room),
        }
    }
}
