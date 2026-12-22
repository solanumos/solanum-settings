use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::Line;
use settings_core::arrange::Order;
use settings_core::keys::Said as Hint;
use solanum_common::words::t;

use super::dialog::Given;
use super::field::control;
use super::list::Sight;
use super::text::{GUTTER, bold, choice, cut, dim, heading, inset};

pub struct Arrange {
    title: String,
    order: Order,
    labels: Vec<String>,
    choices: Vec<(String, String)>,
    chosen: String,
    top: usize,
}

impl Arrange {
    pub fn new(
        title: &str,
        order: Order,
        labels: Vec<String>,
        choices: Vec<(String, String)>,
    ) -> Arrange {
        let chosen = order.lines.iter().chain([&order.off]).flatten().next();
        let chosen = chosen.cloned().unwrap_or_default();
        Arrange {
            title: title.to_string(),
            order,
            labels,
            choices,
            chosen,
            top: 0,
        }
    }

    fn step(&mut self, by: isize) {
        let names: Vec<&String> = self.sections().flatten().collect();
        let at = names.iter().position(|name| **name == self.chosen);
        let last = names.len().saturating_sub(1);
        let at = at.unwrap_or(0).saturating_add_signed(by).min(last);
        self.chosen = names.get(at).map_or(String::new(), |name| name.to_string());
    }

    fn sections(&self) -> impl Iterator<Item = &Vec<String>> {
        self.order.lines.iter().chain([&self.order.off])
    }

    pub fn press(&mut self, key: &KeyEvent) -> Given {
        let shifted = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Left => self.order.shift(&self.chosen, -1),
            KeyCode::Right => self.order.shift(&self.chosen, 1),
            KeyCode::Up if shifted => self.order.shift(&self.chosen, -1),
            KeyCode::Down if shifted => self.order.shift(&self.chosen, 1),
            KeyCode::Up => self.step(-1),
            KeyCode::Down => self.step(1),
            KeyCode::Home => self.step(isize::MIN),
            KeyCode::End => self.step(isize::MAX),
            KeyCode::Delete | KeyCode::Backspace => self.order.off(&self.chosen),
            KeyCode::Enter => return Given::Answer(self.order.value()),
            KeyCode::Esc => return Given::Back,
            _ if control(key, 'c') => return Given::Back,
            _ => {}
        }
        Given::Nothing
    }

    pub fn hints(&self) -> Vec<Hint> {
        [
            ("Up Down", "choose"),
            ("Left Right", "move"),
            ("Enter", "save"),
        ]
        .map(|(keys, word)| (keys, t(word, &[])))
        .to_vec()
    }

    fn label(&self, name: &str) -> String {
        let found = self.choices.iter().find(|(each, _)| each == name);
        found.map_or(name, |(_, label)| label).to_string()
    }

    pub fn draw(&mut self, width: usize, height: usize) -> Sight {
        let room = width.saturating_sub(GUTTER + 1);
        let mut lines: Vec<Line> = Vec::new();
        let mut chosen = 0;
        let off = t("Not shown", &[]);
        let labels = self.labels.iter().chain([&off]);
        for (label, names) in labels.zip(self.sections()) {
            if !lines.is_empty() {
                lines.push(Line::default());
            }
            lines.push(inset(heading(label, room)));
            if names.is_empty() {
                lines.push(inset(Line::from(dim(t("Nothing", &[])))));
            }
            for name in names {
                let on = *name == self.chosen;
                if on {
                    chosen = lines.len();
                }
                lines.push(choice(&self.label(name), on, width));
            }
        }
        let left = height.saturating_sub(2).max(1);
        let top = self.top.max((chosen + 1).saturating_sub(left));
        let top = top.min(chosen.saturating_sub(1));
        self.top = top.min(lines.len().saturating_sub(left));
        let title = Line::from(bold(cut(&self.title, room)));
        let mut shown = vec![inset(title), Line::default()];
        let scrolls = lines.len() > left;
        shown.extend(lines.into_iter().skip(self.top).take(left));
        Sight {
            lines: shown,
            cursor: Some((GUTTER, 2 + chosen - self.top)),
            scrolls,
        }
    }
}
