use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::text::{tail, wide};

#[derive(Clone, Debug, Default)]
pub struct Field {
    letters: Vec<char>,
    at: usize,
}

pub fn control(key: &KeyEvent, letter: char) -> bool {
    key.code == KeyCode::Char(letter) && key.modifiers.contains(KeyModifiers::CONTROL)
}

pub fn typed(key: &KeyEvent) -> Option<char> {
    let held = KeyModifiers::CONTROL | KeyModifiers::ALT;
    match key.code {
        KeyCode::Char(letter) if !letter.is_control() && !key.modifiers.intersects(held) => {
            Some(letter)
        }
        _ => None,
    }
}

impl Field {
    pub fn new(text: &str) -> Field {
        let letters: Vec<char> = text.chars().collect();
        Field {
            at: letters.len(),
            letters,
        }
    }

    pub fn text(&self) -> String {
        self.letters.iter().collect()
    }

    fn rub(&mut self) {
        if self.at > 0 {
            self.at -= 1;
            self.letters.remove(self.at);
        }
    }

    pub fn press(&mut self, key: &KeyEvent) -> bool {
        match key.code {
            KeyCode::Left => self.at = self.at.saturating_sub(1),
            KeyCode::Right => self.at = (self.at + 1).min(self.letters.len()),
            KeyCode::Home => self.at = 0,
            KeyCode::End => self.at = self.letters.len(),
            KeyCode::Backspace => self.rub(),
            KeyCode::Delete if self.at < self.letters.len() => {
                self.letters.remove(self.at);
            }
            _ if control(key, 'h') => self.rub(),
            _ if control(key, 'u') => *self = Field::default(),
            _ => {
                let Some(letter) = typed(key) else {
                    return false;
                };
                self.letters.insert(self.at, letter);
                self.at += 1;
            }
        }
        true
    }

    pub fn shown(&self, room: usize) -> (String, usize) {
        let (before, after) = self.letters.split_at(self.at);
        let before: String = before.iter().collect();
        let before = tail(&before, room.saturating_sub(1));
        let at = wide(&before);
        let mut text = before;
        for letter in after {
            text.push(*letter);
            if wide(&text) > room {
                text.pop();
                break;
            }
        }
        (text, at)
    }
}
