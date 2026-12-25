use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use settings_core::keys::{self, Said as Hint};
use solanum_common::words::t;

use super::code;
use super::list::Sight;
use super::pages::{Notice, Over, Pages, Zone};
use super::text::{
    GUTTER, bold, choice, cut, dim, few, heading, inset, marked, pad, slab, tail, told, wide, wrap,
};

const SIDE: usize = 28;
const NARROW: usize = 76;
const ACROSS: usize = 90;
const SPACIOUS: usize = 64;
const TALL: usize = 22;
const ROOMY: usize = 18;
const SHORT: usize = 14;
const LOW: usize = 10;
const NEAR: usize = 2;
const AIR: usize = 2;
const MARKED: usize = 6;
const MOVES: &str = "Up Down";

type Lines = Vec<Line<'static>>;

struct Keys {
    own: Vec<Hint>,
    always: Vec<Hint>,
    leaves: Hint,
}

struct Place {
    side: usize,
    left: usize,
    across: usize,
    low: usize,
    foot: usize,
}

fn put(frame: &mut Frame, lines: Lines, at: [usize; 4]) {
    let [x, y, width, height] = at.map(|side| side as u16);
    let room = Rect::new(x, y, width, height).intersection(frame.area());
    frame.render_widget(Paragraph::new(lines), room);
}

fn point(frame: &mut Frame, at: Option<(usize, usize)>, x: usize) {
    let area = frame.area();
    if let Some((column, line)) = at {
        let column = (x + column).min(usize::from(area.width.saturating_sub(1)));
        let line = line.min(usize::from(area.height.saturating_sub(1)));
        frame.set_cursor_position((column as u16, line as u16));
    }
}

fn keyed(hints: &[Hint]) -> Line<'static> {
    let mut spans = Vec::new();
    for (keys, word) in hints {
        if !spans.is_empty() {
            spans.push(Span::raw("   "));
        }
        spans.push(Span::raw(keys.replace('_', " ")));
        spans.push(dim(format!(" {word}")));
    }
    Line::from(spans)
}

fn fitted(mut hints: Vec<Hint>, room: usize) -> Line<'static> {
    if keyed(&hints).width() > room && hints.first().is_some_and(|(keys, _)| *keys == MOVES) {
        hints.remove(0);
    }
    while keyed(&hints).width() > room {
        let last = hints.iter().rposition(|(keys, _)| *keys != "Tab");
        hints.remove(last.unwrap_or(0));
    }
    keyed(&hints)
}

fn noticed(notice: &Notice, room: usize) -> Lines {
    match notice.status {
        Some(status) => slab(&marked(status, &notice.text), room),
        None => told(&notice.text, room).into_iter().map(inset).collect(),
    }
}

fn follow(top: usize, chosen: usize, height: usize, all: usize) -> usize {
    let near = NEAR.min(height / 4);
    let last = chosen.saturating_sub(near);
    let first = (chosen + near + 1).saturating_sub(height).min(last);
    let next = top.clamp(first, last);
    let next = match next.abs_diff(top) > 2 * NEAR {
        true => chosen.saturating_sub(height / 2),
        false => next,
    };
    next.min(all.saturating_sub(height))
}

impl Place {
    fn new(width: usize, height: usize) -> Place {
        let side = if width < NARROW { 0 } else { SIDE };
        let edge = if side > 0 { side + GUTTER } else { 0 };
        Place {
            side,
            ..Place::across(edge, width, height)
        }
    }

    fn across(edge: usize, width: usize, height: usize) -> Place {
        let room = width.saturating_sub(edge);
        let across = room.min(ACROSS);
        Place {
            side: 0,
            left: edge + (room - across) / 2,
            across,
            low: height.saturating_sub(1 + usize::from(height >= LOW)),
            foot: height.saturating_sub(1),
        }
    }

    fn room(&self) -> usize {
        self.across.saturating_sub(GUTTER + 1)
    }

    fn below(&self, line: usize) -> [usize; 4] {
        [self.left, line, self.across, self.low - line]
    }

    fn put_keys(&self, frame: &mut Frame, keys: Keys) {
        let (left, room) = (self.left + GUTTER, self.room());
        let leaves = keyed(&[keys.leaves]);
        let end = room.saturating_sub(leaves.width());
        let mut own = keys.own;
        if self.side == 0 {
            own.extend(keys.always);
        } else {
            let always = fitted(keys.always, self.side.saturating_sub(GUTTER));
            let at = [GUTTER, self.foot, self.side - GUTTER, 1];
            put(frame, vec![always], at);
        }
        let own = fitted(own, end.saturating_sub(GUTTER));
        put(frame, vec![own], [left, self.foot, end, 1]);
        put(frame, vec![leaves], [left + end, self.foot, room - end, 1]);
    }
}

impl Pages {
    pub fn paint(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let (width, height) = (area.width as usize, area.height as usize);
        match self.over.pop() {
            Some(over) => self.paint_over(frame, over, width, height),
            None => self.paint_pages(frame, width, height),
        }
    }

    fn paint_over(&mut self, frame: &mut Frame, mut over: Over, width: usize, height: usize) {
        let mut place = Place::new(width, height);
        let spreads = match &over {
            Over::Dialog(dialog, _) => dialog.spreads(place.room()),
            Over::Arrange(..) => false,
            Over::Code(_) => true,
        };
        if spreads {
            place = Place::across(0, width, height);
        }
        if place.side > 0 {
            self.paint_names(frame, &place, false);
        }
        let notice = self.notice.as_ref();
        let notice = notice.map_or(Lines::new(), |notice| noticed(notice, place.room()));
        let room = place.low.saturating_sub(notice.len());
        let Sight { lines, cursor, .. } = match &mut over {
            Over::Dialog(dialog, _) => dialog.draw(place.across, room),
            Over::Arrange(arrange, _) => arrange.draw(place.across, room),
            Over::Code(code) => code::draw(code, place.across, room),
        };
        put(frame, lines, [place.left, 0, place.across, room]);
        put(frame, notice, place.below(room));
        let own = match &over {
            Over::Dialog(dialog, _) => dialog.hints(),
            Over::Arrange(arrange, _) => arrange.hints(),
            Over::Code(_) => Vec::new(),
        };
        let always = match &over {
            Over::Arrange(..) => vec![("Delete", t("take off", &[]))],
            _ => Vec::new(),
        };
        let leaves = match &over {
            Over::Dialog(dialog, _) => dialog.leaves(),
            _ => t("go back", &[]),
        };
        let keys = Keys {
            own,
            always,
            leaves: ("Esc", leaves),
        };
        place.put_keys(frame, keys);
        point(frame, cursor, place.left);
        self.over.push(over);
    }

    fn paint_pages(&mut self, frame: &mut Frame, width: usize, height: usize) {
        let place = Place::new(width, height);
        let named = self.zone == Zone::Pages;
        if place.side > 0 || named {
            self.paint_names(frame, &place, named);
        }
        if place.side > 0 || !named {
            let strip = self.strip(&place, height);
            let room = place.low.saturating_sub(strip.len());
            let sight = self.body(&place, room, height);
            let under = room.min(sight.lines.len() + AIR);
            put(frame, sight.lines, [place.left, 0, place.across, room]);
            put(frame, strip, place.below(under));
            if !named {
                point(frame, sight.cursor, place.left);
            }
        }
        place.put_keys(frame, self.keys(place.room() >= SPACIOUS));
    }

    fn paint_names(&mut self, frame: &mut Frame, place: &Place, held: bool) {
        let across = match place.side {
            0 => place.across,
            side => side,
        };
        let sight = self.names(across, place.low, held);
        if held {
            point(frame, sight.cursor, 0);
        }
        put(frame, sight.lines, [0, 0, across, place.low]);
        if place.side == 0 {
            return;
        }
        let here = sight.cursor.filter(|_| !held).map(|(_, line)| line);
        let wall = (0..place.low).map(|line| match here == Some(line) {
            true => Line::raw("▌"),
            false => Line::from(dim("│")),
        });
        put(frame, wall.collect(), [place.side, 0, 1, place.low]);
    }

    fn names(&mut self, width: usize, height: usize, held: bool) -> Sight {
        let room = width.saturating_sub(GUTTER + 1);
        let (mut lines, mut chosen, mut group) = (Lines::new(), None, "");
        let mut named = Vec::new();
        for (at, page) in self.pages.iter().enumerate() {
            if page.group != group {
                group = page.group;
                if height >= LOW && !lines.is_empty() {
                    lines.push(Line::default());
                }
                if group != page.label {
                    lines.push(inset(heading(&t(group, &[]), room)));
                }
                named.resize(lines.len(), false);
            }
            named.push(true);
            let label = cut(&t(page.label, &[]), room);
            let current = at == self.page && (held || !self.searching());
            chosen = if current { Some(lines.len()) } else { chosen };
            lines.push(match (current, held) {
                (true, true) => choice(&label, true, width),
                (true, false) => inset(Line::from(bold(label))),
                _ => inset(Line::from(dim(label))),
            });
        }
        let all = lines.len();
        let near = chosen.unwrap_or(self.top + height / 2);
        self.top = follow(self.top, near, height, all);
        let empty = lines.get(self.top).is_some_and(|line| line.width() == 0);
        let from = self.top + usize::from(empty);
        let last = (from + height).min(all);
        let more = |words: &str| inset(Line::from(dim(t(words, &[]))));
        let mut lines: Lines = lines.into_iter().take(last).skip(from).collect();
        let (above, below) = (from > 0, last < all);
        if let Some(line) = lines.first_mut().filter(|_| above && height > MARKED) {
            *line = more("↑ more");
        }
        if below && height > MARKED {
            let alone = (from..last - 1).rev().take_while(|at| !named[*at]).count();
            lines.truncate(lines.len() - 1 - alone);
            lines.push(more("↓ more"));
        }
        Sight {
            lines,
            cursor: chosen.map(|chosen| (GUTTER, chosen - from)),
            scrolls: all > height,
        }
    }

    fn title(&self, room: usize, scrolls: bool) -> Line<'static> {
        let count = match self.list.place().filter(|_| scrolls) {
            Some((at, all)) => format!("  {}", t("%d of %d", &[&at, &all])),
            None => String::new(),
        };
        let room = room.saturating_sub(wide(&count));
        let page = self.pages.get(self.page);
        let title = match (self.zone, self.searching()) {
            (Zone::Search, _) => format!("{}_", self.sought(room)),
            (_, true) => self.sought(room),
            _ => page.map_or(String::new(), |page| t(page.label, &[])),
        };
        inset(Line::from(vec![bold(pad(&title, room)), dim(count)]))
    }

    fn sought(&self, room: usize) -> String {
        let search = t("Search:", &[]);
        let room = room.saturating_sub(wide(&search) + GUTTER);
        format!("{search} {}", tail(&self.typed, room))
    }

    fn body(&mut self, place: &Place, height: usize, whole: usize) -> Sight {
        let room = place.room();
        let mut lines = Lines::new();
        let page = self.pages.get(self.page).filter(|_| !self.searching());
        if let Some(page) = page.filter(|_| whole >= ROOMY) {
            let help = wrap(&t(page.help, &[]), room).into_iter();
            lines.extend(help.map(|line| inset(Line::from(dim(line)))));
        }
        if whole >= LOW {
            lines.push(Line::default());
        }
        if self.list.bare() {
            let words = match self.searching() {
                true => t(
                    "Nothing matches %s. Press Esc to clear the search",
                    &[&tail(&self.typed, room)],
                ),
                false => t("Nothing to show here", &[]),
            };
            lines.extend(told(&words, room).into_iter().map(inset));
        }
        let above = lines.len() + 1;
        let left = height.saturating_sub(above).max(1);
        let sight = self.list.draw(self.zone == Zone::Rows, place.across, left);
        lines.insert(0, self.title(room, sight.scrolls));
        lines.extend(sight.lines);
        let cursor = match self.zone {
            Zone::Search => Some((GUTTER + wide(&self.sought(room)), 0)),
            _ => sight.cursor.map(|(x, y)| (x, y + above)),
        };
        Sight {
            lines,
            cursor: cursor.or(Some((GUTTER, 0))),
            scrolls: sight.scrolls,
        }
    }

    fn strip(&self, place: &Place, height: usize) -> Lines {
        let room = place.room();
        let (least, most) = match height {
            TALL.. => (2, 4),
            SHORT.. => (1, 2),
            _ => (0, 0),
        };
        let help = match self.zone {
            Zone::Rows if most > 0 => self.list.help(place.across),
            _ => String::new(),
        };
        let help = few(&help, room, most.max(1));
        let mut lines: Lines = help.into_iter().map(inset).collect();
        lines.resize(lines.len().max(least), Line::default());
        if let Some(notice) = &self.notice {
            lines.splice(0..0, noticed(notice, room));
        }
        if !lines.is_empty() && height >= LOW {
            lines.insert(0, Line::default());
        }
        lines
    }

    fn keys(&self, spacious: bool) -> Keys {
        let mut own = match self.zone {
            Zone::Pages => keys::said(&keys::PAGES),
            Zone::Search if self.list.bare() => Vec::new(),
            Zone::Search => vec![("Down", t("results", &[]))],
            Zone::Rows => match self.list.current() {
                Some(entry) => entry.hints.clone(),
                None => Vec::new(),
            },
        };
        let moves = spacious || self.zone == Zone::Pages;
        own.retain(|(keys, _)| *keys != "?" && (moves || *keys != MOVES));
        let next = match self.zone {
            Zone::Pages => "rows",
            _ => "pages",
        };
        let mut always = vec![("Tab", t(next, &[]))];
        if self.zone != Zone::Search {
            always.push(("?", t("keys", &[])));
        }
        let leaves = match self.typed.is_empty() {
            true => "close",
            false => "clear",
        };
        Keys {
            own,
            always,
            leaves: ("Esc", t(leaves, &[])),
        }
    }
}
