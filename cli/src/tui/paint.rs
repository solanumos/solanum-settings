use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use settings_core::keys::{self, Said as Hint};
use solanum_common::status::Status;
use solanum_common::words::t;

use super::list::Sight;
use super::pages::{Notice, Over, Pages, Zone};
use super::text::{bold, cut, dim, flip, pad, tag, tail, wide, wrap};
use super::{code, list};

const SIDE: usize = 28;
const NARROW: usize = 60;
const ROOMY: usize = 18;
const LOW: usize = 10;
const STRIP: usize = 3;

type Lines = Vec<Line<'static>>;

fn put(frame: &mut Frame, lines: Lines, at: [usize; 4]) {
    let [x, y, width, height] = at.map(|side| side as u16);
    let room = Rect::new(x, y, width, height).intersection(frame.area());
    frame.render_widget(Paragraph::new(lines), room);
}

fn point(frame: &mut Frame, at: Option<(usize, usize)>, [x, y]: [usize; 2]) {
    let area = frame.area();
    if let Some((column, line)) = at {
        let column = (x + column).min(usize::from(area.width.saturating_sub(1)));
        let line = (y + line).min(usize::from(area.height.saturating_sub(1)));
        frame.set_cursor_position((column as u16, line as u16));
    }
}

fn hinted(hints: &[Hint], width: usize) -> Lines {
    let mut lines: Vec<String> = vec![String::new()];
    for (keys, word) in hints {
        let hint = format!("{} {word}", keys.replace('_', " "));
        let line = lines.last().map_or(0, |line| wide(line));
        if line > 0 && line + 3 + wide(&hint) > width {
            lines.push(String::new());
        }
        if let Some(line) = lines.last_mut() {
            if !line.is_empty() {
                line.push_str(" · ");
            }
            line.push_str(&hint);
        }
    }
    let lines = lines.into_iter();
    lines.map(|line| Line::from(dim(line))).collect()
}

fn fitted(hints: &[Hint], width: usize, height: usize) -> Lines {
    let most = (height / 4).max(1);
    let fits = |from: &usize| hinted(&hints[*from..], width).len() <= most;
    let last = hints.len().saturating_sub(1);
    let from = (0..last).find(fits).unwrap_or(last);
    hinted(&hints[from..], width)
}

fn noticed(notice: &Notice, width: usize) -> Lines {
    let text = format!("{} {}", tag(notice.status), notice.text);
    let lines = wrap(&text, width).into_iter();
    lines
        .map(|line| match notice.status {
            Status::Fail => Line::from(flip(pad(&line, width))),
            _ => Line::from(line),
        })
        .collect()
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
        let hints = match &over {
            Over::Dialog(dialog, _) => dialog.hints(),
            Over::Arrange(arrange, _) => arrange.hints(),
            Over::Code(_) => vec![("Esc", t("go back", &[]))],
        };
        let mut foot = fitted(&hints, width, height);
        if let Some(notice) = &self.notice {
            foot.splice(0..0, noticed(notice, width));
        }
        let top = height.saturating_sub(foot.len());
        let room = top.saturating_sub(1);
        let Sight { lines, cursor } = match &mut over {
            Over::Dialog(dialog, _) => dialog.draw(width, room),
            Over::Arrange(arrange, _) => arrange.draw(width, room),
            Over::Code(code) => code::draw(code, width, top),
        };
        put(frame, lines, [0, 0, width, top]);
        put(frame, foot, [0, top, width, height - top]);
        point(frame, cursor, [0, 0]);
        self.over.push(over);
    }

    fn paint_pages(&mut self, frame: &mut Frame, width: usize, height: usize) {
        let foot = self.foot(width, height);
        let top = height.saturating_sub(foot.len());
        let narrow = width < NARROW;
        let side = match (narrow, self.zone) {
            (true, Zone::Pages) => width,
            (true, _) => 0,
            (false, _) => SIDE.min(width / 3),
        };
        if side > 0 {
            let sight = self.side(side, top);
            put(frame, sight.lines, [0, 0, side, top]);
            if self.zone == Zone::Pages {
                point(frame, sight.cursor, [0, 0]);
            }
        }
        if side < width {
            let left = if narrow { 0 } else { side + 2 };
            if !narrow {
                let wall = (0..top).map(|_| Line::from(dim("│")));
                put(frame, wall.collect(), [side, 0, 1, top]);
            }
            let body = width - left;
            let sight = self.body(body, top);
            put(frame, sight.lines, [left, 0, body, top]);
            if self.zone != Zone::Pages {
                point(frame, sight.cursor, [left, 0]);
            }
        }
        put(frame, foot, [0, top, width, height - top]);
    }

    fn side(&self, width: usize, height: usize) -> Sight {
        let (mut lines, mut chosen, mut group) = (Lines::new(), 0, "");
        let held = self.zone == Zone::Pages;
        for (at, page) in self.pages.iter().enumerate() {
            if page.group != group {
                group = page.group;
                if group != page.label {
                    lines.push(Line::from(dim(cut(&t(group, &[]), width))));
                }
            }
            let label = cut(&t(page.label, &[]), width.saturating_sub(3));
            let current = at == self.page && (held || !self.searching());
            if current {
                chosen = lines.len();
            }
            lines.push(match (current, held) {
                (true, true) => {
                    let label = pad(&format!(" {label}"), width.saturating_sub(1));
                    Line::from(vec![Span::raw(">"), flip(label)])
                }
                (true, false) => Line::from(vec![Span::raw("> "), bold(label)]),
                _ => Line::from(format!("  {label}")),
            });
        }
        let most = lines.len().saturating_sub(height);
        let top = chosen.saturating_sub(height / 2).min(most);
        let lines = lines.into_iter().skip(top).take(height).collect();
        Sight {
            lines,
            cursor: Some((2, chosen - top)),
        }
    }

    fn body(&mut self, width: usize, height: usize) -> Sight {
        let page = self.pages.get(self.page);
        let (label, help) = page.map_or((String::new(), String::new()), |page| {
            (t(page.label, &[]), t(page.help, &[]))
        });
        let (at, all) = self.list.place();
        let place = match all {
            0 => String::new(),
            _ => t("%d of %d", &[&at, &all]),
        };
        let search = t("Search:", &[]);
        let typing = self.zone == Zone::Search;
        let room = width.saturating_sub(wide(&search) + wide(&place) + 4);
        let typed = tail(&self.typed, room);
        let title = match typing || self.searching() {
            true if typing => format!("{search} {typed}_"),
            true => format!("{search} {typed}"),
            false => label,
        };
        let mut lines = vec![list::head(title, &place, width)];
        if !self.searching() && height >= ROOMY - 5 {
            let help = wrap(&help, width).into_iter();
            lines.extend(help.map(|line| Line::from(dim(line))));
        }
        if height >= LOW / 2 {
            lines.push(Line::default());
        }
        if all == 0 {
            let words = match self.searching() {
                true => t(
                    "Nothing matches %s. Press Esc to clear the search",
                    &[&typed],
                ),
                false => t("Nothing to show here", &[]),
            };
            lines.extend(wrap(&words, width).into_iter().map(Line::from));
        }
        let above = lines.len();
        let left = height.saturating_sub(above).max(1);
        let sight = self.list.draw(self.zone == Zone::Rows, width, left);
        lines.extend(sight.lines);
        let cursor = match typing {
            true => Some((wide(&search) + 1 + wide(&typed), 0)),
            false => sight.cursor.map(|(x, y)| (x, y + above)),
        };
        Sight {
            lines,
            cursor: cursor.or(Some((0, 0))),
        }
    }

    fn hints(&self) -> Vec<Hint> {
        let mut hints = match self.zone {
            Zone::Pages => keys::said(&keys::PAGES),
            Zone::Search => vec![("Down", t("results", &[]))],
            Zone::Rows => match self.list.current() {
                Some(entry) => entry.hints.clone(),
                None => Vec::new(),
            },
        };
        hints.retain(|(keys, _)| *keys != "?");
        let next = match self.zone {
            Zone::Pages => "rows",
            _ => "pages",
        };
        hints.push(("Tab", t(next, &[])));
        if self.zone != Zone::Search {
            hints.push(("?", t("keys", &[])));
        }
        let leaves = match self.typed.is_empty() {
            true => "close",
            false => "clear",
        };
        hints.push(("Esc", t(leaves, &[])));
        hints
    }

    fn foot(&self, width: usize, height: usize) -> Lines {
        let mut lines = Lines::new();
        if height >= LOW {
            lines.push(Line::default());
        }
        if height >= ROOMY {
            let help = match (self.zone, self.list.current()) {
                (Zone::Pages, _) | (_, None) => String::new(),
                (_, Some(entry)) => entry.help.clone(),
            };
            let mut help = wrap(&help, width);
            help.resize(STRIP, String::new());
            lines.extend(help.into_iter().map(Line::from));
        }
        if let Some(notice) = &self.notice {
            lines.extend(noticed(notice, width));
        }
        lines.extend(fitted(&self.hints(), width, height));
        lines
    }
}
