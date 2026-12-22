use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use settings_core::job::Code;

use super::list::Sight;
use super::text::{bold, cut, wrap};

const QUIET: usize = 2;
const BESIDE: usize = 20;

fn dark(rows: &[String], x: usize, y: usize) -> bool {
    let row = y.checked_sub(QUIET).and_then(|y| rows.get(y));
    let cell = row.zip(x.checked_sub(QUIET));
    cell.and_then(|(row, x)| row.as_bytes().get(x)) == Some(&b'1')
}

fn half(rows: &[String], x: usize, y: usize) -> char {
    match (dark(rows, x, y), dark(rows, x, y + 1)) {
        (true, true) => ' ',
        (true, false) => '▄',
        (false, true) => '▀',
        (false, false) => '█',
    }
}

pub fn draw(code: &Code, width: usize, room: usize) -> Sight {
    let size = code.rows.len() + 2 * QUIET;
    let tall = size.div_ceil(2);
    let style = Style::new().fg(Color::White).bg(Color::Black);
    let row = |y: usize| {
        let cells: String = (0..size).map(|x| half(&code.rows, x, 2 * y)).collect();
        Span::styled(cells, style)
    };
    let mut words: Vec<String> = Vec::new();
    let beside = width.saturating_sub(size + 2);
    let across = if beside >= BESIDE { beside } else { width };
    for (label, value) in &code.words {
        words.extend(wrap(&format!("{label}: {value}"), across));
    }
    let mut lines = vec![Line::from(bold(cut(&code.title, width)))];
    if beside < BESIDE {
        lines.extend(words.drain(..).map(Line::from));
    }
    let mut words = words.into_iter();
    lines.extend((0..tall).map(|y| {
        let said = words.next().unwrap_or_default();
        Line::from(vec![row(y), Span::raw(format!("  {said}"))])
    }));
    lines.truncate(room);
    Sight {
        lines,
        cursor: Some((0, 0)),
        scrolls: false,
    }
}
