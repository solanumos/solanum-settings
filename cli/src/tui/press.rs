use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent};
use settings_core::desktop;
use settings_core::job::Key;
use settings_core::question::Asks;
use settings_core::row::Kind;
use settings_core::sent::Sent;

use super::dialog::Given;
use super::entry::Spot;
use super::field::{control, typed};
use super::pages::{Over, Pages, Then, Zone};

const FAR: isize = 10;
const HELD: Duration = Duration::from_millis(700);
const REPEATS: Duration = Duration::from_millis(350);

fn walks(key: KeyCode) -> bool {
    match key {
        KeyCode::Up | KeyCode::Down | KeyCode::Left | KeyCode::Right => true,
        KeyCode::Home | KeyCode::End | KeyCode::PageUp | KeyCode::PageDown => true,
        key => matches!(key, KeyCode::Enter | KeyCode::Char(' ')),
    }
}

impl Pages {
    fn repeats(&mut self, key: &KeyEvent) -> bool {
        let now = Instant::now();
        let held = |until: &Instant| key.code == KeyCode::Enter && now < *until;
        let held = self.enters.take().filter(held);
        self.enters = held.map(|_| now + REPEATS);
        held.is_some()
    }

    pub fn press(&mut self, key: &KeyEvent) {
        if self.repeats(key) {
            return;
        }
        let place = |pages: &Pages| (pages.began, pages.zone, pages.list.spot.clone());
        let (before, asked) = (place(self), !self.over.is_empty());
        self.pressed(key);
        let asks = asked || !self.over.is_empty();
        if key.code == KeyCode::Enter && (asks || before != place(self)) {
            self.wary();
        }
    }

    pub fn wary(&mut self) {
        self.enters = Some(Instant::now() + HELD);
    }

    fn pressed(&mut self, key: &KeyEvent) {
        if let Some(over) = self.over.pop() {
            return self.press_over(over, key);
        }
        self.moved();
        if matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
            self.zone = match self.zone {
                Zone::Pages => Zone::Rows,
                _ => Zone::Pages,
            };
            return;
        }
        if control(key, 'c') {
            return self.close();
        }
        match self.zone {
            Zone::Rows => self.press_rows(key),
            Zone::Search => self.press_search(key),
            Zone::Pages => self.press_pages(key),
        }
    }

    fn kind(&self, key: &Key) -> Option<Kind> {
        if !self.list.current()?.acts {
            return None;
        }
        match key {
            Key::Row(name) => self.held.row(name).map(|row| row.kind),
            _ => self.held.item(key)?.control.map(|control| control.kind),
        }
    }

    fn step(&mut self, by: isize) {
        self.flush();
        self.list.step(by);
    }

    fn press_rows(&mut self, key: &KeyEvent) {
        if self.list.holds() && walks(key.code) {
            return self.list.land();
        }
        match key.code {
            KeyCode::Up => self.step(-1),
            KeyCode::Down => self.step(1),
            KeyCode::PageUp => self.step(-FAR),
            KeyCode::PageDown => self.step(FAR),
            KeyCode::Home => self.step(isize::MIN),
            KeyCode::End => self.step(isize::MAX),
            KeyCode::Enter => self.enter(),
            KeyCode::Char(' ') => self.space(),
            KeyCode::Left => self.nudge(-1),
            KeyCode::Right => self.nudge(1),
            KeyCode::Esc => self.back(),
            _ => self.press_any(key),
        }
    }

    fn spot(&self) -> Option<Spot> {
        self.list.current().map(|entry| entry.spot.clone())
    }

    fn back(&mut self) {
        match self.spot() {
            Some(Spot::Run(key)) if self.shut(&key) => {}
            Some(Spot::At(Key::Inside(list, id, _))) => {
                self.held.turn(&list, &id, false);
                self.list.reach(Some(Spot::At(Key::Item(list, id))));
            }
            _ => self.leave(),
        }
    }

    fn shut(&mut self, key: &Key) -> bool {
        let shut = self.held.close(key);
        if shut {
            self.list.reach(Some(Spot::At(key.clone())));
        }
        shut
    }

    fn leave(&mut self) {
        if self.typed.is_empty() {
            return self.close();
        }
        self.zone = Zone::Rows;
        self.find(String::new());
    }

    fn enter(&mut self) {
        let key = match self.spot() {
            Some(Spot::At(key)) => key,
            Some(Spot::Run(key)) => {
                if !self.shut(&key) {
                    self.held.halt(&key);
                }
                return;
            }
            None => return,
        };
        self.flush();
        if let Some(kind) = self.kind(&key) {
            return self.enter_row(&key, kind);
        }
        if let Key::Row(name) = &key {
            let needs = self.held.row(name).is_some_and(|row| row.needs_desktop());
            if desktop::without() && needs {
                self.without();
            }
            return;
        }
        let item = self.held.item(&key);
        if let Some(action) = item.and_then(|item| item.actions.into_iter().next()) {
            self.chosen(&key, action);
        }
    }

    fn enter_row(&mut self, key: &Key, kind: Kind) {
        match kind {
            Kind::Toggle => self.flip(key),
            Kind::Choice => self.pick(key),
            Kind::Time | Kind::Text => self.edit(key, kind),
            Kind::Slider | Kind::Note => {}
            Kind::Button | Kind::Arrange => {
                let Key::Row(name) = key else {
                    return;
                };
                match self.held.row(name).cloned() {
                    Some(row) if kind == Kind::Button => self.change(&row, None),
                    Some(row) => self.arrange(&row),
                    None => {}
                }
            }
        }
    }

    fn flip(&mut self, key: &Key) {
        if let Some(value) = self.held.flipped(key) {
            self.set(key, value);
        }
    }

    fn space(&mut self) {
        let Some(Spot::At(key)) = self.spot() else {
            return;
        };
        match self.kind(&key) {
            Some(Kind::Toggle) => self.flip(&key),
            Some(_) => {}
            None => self.more(&key),
        }
    }

    fn nudge(&mut self, by: isize) {
        let spot = self.spot();
        let key = spot.and_then(|spot| match spot {
            Spot::At(key) => Some(key),
            Spot::Run(_) => None,
        });
        let kind = key.as_ref().and_then(|key| self.kind(key));
        let next = match (&key, kind) {
            (Some(key), Some(Kind::Choice)) => {
                let value = self.held.value(key).unwrap_or_default();
                let choices = self.held.options(key);
                let at = choices.iter().position(|(each, _)| *each == value);
                let at = at.map_or(0, |at| at.saturating_add_signed(by));
                choices.get(at).map(|(each, _)| each.clone())
            }
            (Some(Key::Row(name)), Some(Kind::Slider)) => {
                let value = self.held.value(&Key::Row(name.clone()));
                let row = self.held.row(name);
                row.and_then(|row| row.stepped(&value?, by as f64))
            }
            _ => {
                if by < 0 {
                    self.zone = Zone::Pages;
                }
                return;
            }
        };
        if let (Some(key), Some(next)) = (key, next) {
            if self.held.value(&key).as_ref() != Some(&next) {
                self.set_soon(&key, &next);
            }
        }
    }

    fn press_any(&mut self, key: &KeyEvent) {
        match key.code {
            KeyCode::Esc => self.leave(),
            KeyCode::Char('?') => self.sheet(),
            KeyCode::Char('/') => self.zone = Zone::Search,
            KeyCode::Backspace if !self.typed.is_empty() => {
                self.zone = Zone::Search;
                self.press_search(key);
            }
            _ => {
                if let Some(letter) = typed(key).filter(|letter| *letter != ' ') {
                    self.zone = Zone::Search;
                    self.find(format!("{}{letter}", self.typed));
                }
            }
        }
    }

    fn press_search(&mut self, key: &KeyEvent) {
        let mut text = self.typed.clone();
        match key.code {
            KeyCode::Esc => {
                self.zone = Zone::Rows;
                text.clear();
            }
            KeyCode::Enter | KeyCode::Down => self.zone = Zone::Rows,
            KeyCode::Backspace => {
                text.pop();
            }
            _ if control(key, 'h') => {
                text.pop();
            }
            _ if control(key, 'u') => text.clear(),
            _ => text.extend(typed(key)),
        }
        if text != self.typed {
            self.find(text);
        }
    }

    fn press_pages(&mut self, key: &KeyEvent) {
        let last = self.pages.len().saturating_sub(1);
        let next = match key.code {
            KeyCode::Up => self.page.saturating_sub(1),
            KeyCode::Down => (self.page + 1).min(last),
            KeyCode::PageUp => self.page.saturating_add_signed(-FAR),
            KeyCode::PageDown => self.page.saturating_add_signed(FAR).min(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            KeyCode::Enter | KeyCode::Right | KeyCode::Char(' ') => {
                if !self.typed.is_empty() {
                    self.turn(self.page);
                }
                self.zone = Zone::Rows;
                return;
            }
            _ => return self.press_any(key),
        };
        if next != self.page || !self.typed.is_empty() {
            self.pass(next);
        }
    }

    fn press_over(&mut self, over: Over, key: &KeyEvent) {
        match over {
            Over::Code(_) => {}
            Over::Arrange(mut arrange, row) => match arrange.press(key) {
                Given::Nothing => self.over.push(Over::Arrange(arrange, row)),
                Given::Back => {}
                Given::Answer(value) => self.set(&row, &value),
            },
            Over::Dialog(mut dialog, then) => match dialog.press(key) {
                Given::Nothing => self.over.push(Over::Dialog(dialog, then)),
                Given::Back => {
                    if let Then::Answer(key) = then {
                        self.held.model.answer(&key, None);
                    }
                }
                Given::Answer(text) => {
                    let why = match &then {
                        Then::Set(key) => self.refused(key, &text),
                        _ => None,
                    };
                    match why {
                        Some(why) => {
                            dialog.refuse(&why);
                            self.over.push(Over::Dialog(dialog, then));
                        }
                        None => self.then(then, text),
                    }
                }
            },
        }
    }

    fn refused(&self, key: &Key, text: &str) -> Option<String> {
        let Key::Row(name) = key else {
            return None;
        };
        let row = self.held.row(name)?;
        let typed = matches!(row.kind, Kind::Time | Kind::Text);
        typed.then(|| row.takes(text).err()).flatten()
    }

    fn then(&mut self, then: Then, text: String) {
        match then {
            Then::Nothing => {}
            Then::Leave => self.stop(),
            Then::Answer(key) => self.held.model.answer(&key, Some(text)),
            Then::Act(key, action) => {
                let asks = action.asks.as_ref().map(|question| question.asks);
                if asks == Some(Asks::Text) {
                    self.sent = Sent::new(&key, &action.name, &text);
                }
                self.act(&key, &action, &text);
            }
            Then::Set(key) => {
                if self.held.value(&key).as_ref() != Some(&text) {
                    self.sent = Sent::new(&key, "", &text);
                    self.set(&key, &text);
                }
            }
            Then::More(key, actions) => {
                let at = text.parse::<usize>().ok();
                if let Some(action) = at.and_then(|at| actions.get(at)) {
                    self.chosen(&key, action.clone());
                }
            }
        }
    }
}
