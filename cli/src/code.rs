use std::io::{self, IsTerminal};

use settings_core::job::Code;

const QUIET: usize = 2;

fn dark(rows: &[String], x: usize, y: usize) -> bool {
    let row = y.checked_sub(QUIET).and_then(|y| rows.get(y));
    let cell = row.zip(x.checked_sub(QUIET));
    cell.and_then(|(row, x)| row.as_bytes().get(x)) == Some(&b'1')
}

pub fn show(code: Code) {
    for (label, value) in &code.words {
        println!("{label}  {value}");
    }
    let size = code.rows.len() + 2 * QUIET;
    let cell = |x, y| match dark(&code.rows, x, y) {
        true => "  ",
        false => "██",
    };
    for y in 0..size {
        let line: String = (0..size).map(|x| cell(x, y)).collect();
        match io::stdout().is_terminal() {
            true => println!("\x1b[97;40m{line}\x1b[0m"),
            false => println!("{line}"),
        }
    }
}
