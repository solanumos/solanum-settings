use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use settings_core::job::Code;
use solanum_common::words::t;

use super::list::Sight;
use super::text::{GUTTER, bold, console, cut, inset, told};

const EDGES: [usize; 2] = [4, 2];
const BESIDE: usize = 20;
const LIGHT: Color = Color::Rgb(255, 255, 255);
const DARK: Color = Color::Rgb(0, 0, 0);

struct Drawn<'a> {
    rows: &'a [String],
    edge: usize,
    whole: bool,
}

impl Drawn<'_> {
    fn dark(&self, x: usize, y: usize) -> bool {
        let row = y.checked_sub(self.edge).and_then(|y| self.rows.get(y));
        let cell = row.zip(x.checked_sub(self.edge));
        cell.and_then(|(row, x)| row.as_bytes().get(x)) == Some(&b'1')
    }

    fn half(&self, x: usize, y: usize) -> char {
        match (self.dark(x, y), self.dark(x, y + 1)) {
            (true, true) => ' ',
            (true, false) => '▄',
            (false, true) => '▀',
            (false, false) => '█',
        }
    }

    fn size(&self) -> usize {
        self.rows.len() + 2 * self.edge
    }

    fn wide(&self) -> usize {
        if self.whole {
            2 * self.size()
        } else {
            self.size()
        }
    }

    fn high(&self) -> usize {
        if self.whole {
            self.size()
        } else {
            self.size().div_ceil(2)
        }
    }

    fn row(&self, line: usize) -> Vec<Span<'static>> {
        let across = 0..self.size();
        if self.whole {
            let paper = |x| if self.dark(x, line) { DARK } else { LIGHT };
            let cell = |x| Span::styled("  ", Style::new().bg(paper(x)));
            return across.map(cell).collect();
        }
        let cells: String = across.map(|x| self.half(x, 2 * line)).collect();
        vec![Span::styled(cells, Style::new().fg(LIGHT).bg(DARK))]
    }
}

pub fn draw(code: &Code, width: usize, height: usize) -> Sight {
    let room = width.saturating_sub(GUTTER + 1);
    let drawn = EDGES.map(|edge| Drawn {
        rows: &code.rows,
        edge,
        whole: console(),
    });
    let words: Vec<String> = code
        .words
        .iter()
        .map(|(label, value)| format!("{label}: {value}"))
        .collect();
    let words = |room: usize| words.iter().flat_map(move |line| told(line, room));
    let title = inset(Line::from(bold(cut(&code.title, room))));
    let mut lines = vec![title, Line::default()];
    let fits = |drawn: &&Drawn| {
        let beside = drawn.wide() + GUTTER + BESIDE <= room;
        let above = words(room).filter(|_| !beside).count();
        drawn.wide() <= room && above + drawn.high() + lines.len() <= height
    };
    let Some(drawn) = drawn.iter().find(fits) else {
        let [wide, high] = [drawn[1].wide() + GUTTER + 1, drawn[1].high() + 4];
        let small = "The code to scan needs a terminal of %d by %d. Make this one larger";
        let small = told(&t(small, &[&wide, &high]), room);
        lines.extend(small.into_iter().map(inset));
        lines.push(Line::default());
        lines.extend(words(room).map(inset));
        return seen(lines);
    };
    let left = room.saturating_sub(drawn.wide() + GUTTER);
    if left < BESIDE {
        lines.extend(words(room).map(inset));
    }
    let mut beside = words(left.max(1)).filter(|_| left >= BESIDE);
    lines.extend((0..drawn.high()).map(|line| {
        let mut spans = drawn.row(line);
        spans.push(Span::raw("  "));
        spans.extend(beside.next().unwrap_or_default().spans);
        inset(Line::from(spans))
    }));
    seen(lines)
}

fn seen(lines: Vec<Line<'static>>) -> Sight {
    Sight {
        lines,
        cursor: Some((GUTTER, 0)),
        scrolls: false,
    }
}
