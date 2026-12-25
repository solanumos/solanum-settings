use crossterm::event::{KeyCode, KeyEvent};
use ratatui::text::{Line, Span};
use settings_core::browse::Found;
use settings_core::chords;
use settings_core::keys::Said as Hint;
use settings_core::question::{Asks, Question, leaves};
use solanum_common::status::Status;
use solanum_common::words::t;

use super::field::{Field, control};
use super::list::Sight;
use super::text::{
    GUTTER, bold, choice, columns, cut, dim, inset, marked, plain, slab, told, wide, wrap,
};

const ANSWER: usize = 24;

pub enum Given {
    Nothing,
    Back,
    Answer(String),
}

pub struct Menu {
    pub items: Vec<(String, String)>,
    typed: String,
    at: usize,
    top: usize,
    down: usize,
    page: usize,
    last: usize,
}

pub struct Entered {
    pub question: Question,
    field: Field,
    pub found: Option<Found>,
    files: Vec<String>,
    wrong: String,
    verb: String,
}

pub enum Body {
    Menu(Menu),
    Field(Box<Entered>),
}

pub struct Dialog {
    title: String,
    text: String,
    leave: String,
    columns: bool,
    help: String,
    pub body: Body,
}

fn hint(keys: &'static str, word: &str) -> Hint {
    (keys, t(word, &[]))
}

impl Menu {
    fn new(items: Vec<(String, String)>) -> Menu {
        Menu {
            items,
            typed: String::new(),
            at: 0,
            top: 0,
            down: 0,
            page: 1,
            last: 0,
        }
    }

    fn found(&self) -> Vec<&(String, String)> {
        let typed = self.typed.to_lowercase();
        let fits = |item: &&(String, String)| item.1.to_lowercase().contains(&typed);
        self.items.iter().filter(fits).collect()
    }

    fn walk(&mut self, by: isize) {
        if self.items.is_empty() {
            self.down = self.down.saturating_add_signed(by).min(self.last);
            return;
        }
        self.at = self.at.saturating_add_signed(by).min(self.found().len());
    }

    fn search(&mut self, key: &KeyEvent) {
        let mut field = Field::new(&self.typed);
        if !self.items.is_empty() && field.press(key) {
            self.typed = field.text();
            self.at = usize::from(!self.typed.is_empty() && !self.found().is_empty());
        }
    }

    fn press(&mut self, key: &KeyEvent) -> Given {
        let page = self.page as isize;
        match key.code {
            KeyCode::Up | KeyCode::BackTab => self.walk(-1),
            KeyCode::Down | KeyCode::Tab => self.walk(1),
            KeyCode::PageUp => self.down = self.down.saturating_sub(self.page),
            KeyCode::PageDown if self.last > 0 => {
                self.down = (self.down + self.page).min(self.last)
            }
            KeyCode::PageDown => self.walk(page),
            KeyCode::Home => self.walk(isize::MIN),
            KeyCode::End => self.walk(isize::MAX),
            KeyCode::Enter => {
                let item = self.at.checked_sub(1);
                let found = self.found();
                let item = item.and_then(|at| found.get(at));
                return item.map_or(Given::Back, |item| Given::Answer(item.0.clone()));
            }
            KeyCode::Esc if !self.typed.is_empty() => {
                self.typed.clear();
                self.at = 0;
            }
            KeyCode::Esc | KeyCode::Left => return Given::Back,
            KeyCode::Char('?') if self.items.is_empty() => return Given::Back,
            KeyCode::Right => {}
            _ => self.search(key),
        }
        Given::Nothing
    }

    fn draw(&mut self, text: &[Line<'static>], back: String, width: usize, room: usize) -> Sight {
        let found = self.found();
        let found = found.iter().map(|item| item.1.clone());
        let items: Vec<String> = std::iter::once(back).chain(found).collect();
        let search = usize::from(!self.typed.is_empty());
        let gap = usize::from(!text.is_empty());
        let least = items.len().min(room / 2).max(1);
        let page = room.saturating_sub(least + gap + search).max(1);
        let last = text.len().saturating_sub(page);
        let down = self.down.min(last);
        let mut lines: Vec<Line> = Vec::new();
        lines.extend(text.iter().skip(down).take(page).cloned());
        if gap > 0 {
            lines.push(Line::default());
        }
        if search > 0 {
            let typed = format!("{} {}_", t("Search:", &[]), self.typed);
            let typed = cut(&typed, width.saturating_sub(GUTTER + 1));
            lines.push(inset(Line::from(typed)));
        }
        let left = room.saturating_sub(lines.len()).max(1);
        let top = self
            .top
            .max((self.at + 1).saturating_sub(left))
            .min(self.at);
        let longest = items.iter().map(|item| wide(item)).max().unwrap_or(0);
        let slab = width.min(longest.max(ANSWER) + GUTTER + 1);
        let cursor = Some((GUTTER, lines.len() + self.at - top));
        let rows = items.iter().enumerate().skip(top).take(left);
        lines.extend(rows.map(|(at, item)| match at == 0 && self.at > 0 {
            true => inset(Line::from(dim(item.clone()))),
            false => choice(item, at == self.at, slab),
        }));
        (self.top, self.down, self.page, self.last) = (top, down, page, last);
        Sight {
            lines,
            cursor,
            scrolls: last > 0 || items.len() > left,
        }
    }

    fn hints(&self) -> Vec<Hint> {
        let mut hints = Vec::new();
        match (self.items.is_empty(), self.last > 0) {
            (true, true) => hints.push(hint("Up Down", "scroll")),
            (true, false) => {}
            (false, scrolls) => {
                hints.push(hint("Up Down", "move"));
                hints.push(hint("Enter", "choose"));
                if scrolls {
                    hints.push(hint("Page_Up Page_Down", "scroll"));
                }
            }
        }
        hints
    }
}

impl Entered {
    fn browses(&self) -> bool {
        matches!(self.question.asks, Asks::File | Asks::Folder | Asks::Files)
    }

    pub fn looks(&self) -> Option<String> {
        let typed = self.field.text();
        let stale = self.found.as_ref().is_none_or(|found| found.typed != typed);
        (self.browses() && stale).then_some(typed)
    }

    fn complete(&mut self) {
        let common = self.found.as_ref().map(Found::common);
        let longer = common.filter(|common| common.len() > self.field.text().len());
        if let Some(common) = longer {
            self.field = Field::new(&common);
        }
    }

    fn path(&mut self, typed: &str) -> Given {
        if typed.is_empty() && !self.files.is_empty() {
            return Given::Answer(self.files.join("\n"));
        }
        let Some(path) = self.question.path(typed) else {
            let words = match self.question.asks {
                Asks::Folder => "There's no folder %s",
                _ => "There's no file %s",
            };
            self.wrong = t(words, &[&typed]);
            return Given::Nothing;
        };
        if self.question.asks != Asks::Files {
            return Given::Answer(path);
        }
        if !self.files.contains(&path) {
            self.files.push(path);
        }
        self.field = Field::default();
        Given::Nothing
    }

    fn enter(&mut self) -> Given {
        let typed = self.field.text();
        match self.question.asks {
            _ if self.browses() => self.path(&typed),
            Asks::Keys => match chords::fits(&typed) {
                Ok(chord) => Given::Answer(chord),
                Err(why) => {
                    self.wrong = why;
                    Given::Nothing
                }
            },
            Asks::Text => Given::Answer(typed.trim().to_string()),
            _ => Given::Answer(typed),
        }
    }

    fn press(&mut self, key: &KeyEvent) -> Given {
        self.wrong.clear();
        match key.code {
            KeyCode::Esc => return Given::Back,
            KeyCode::Enter => return self.enter(),
            KeyCode::Tab if self.browses() => self.complete(),
            _ => {
                self.field.press(key);
            }
        }
        Given::Nothing
    }

    fn about(&self) -> String {
        let secret = "Nothing shows while you type it";
        let items = &self.question.items;
        match self.question.asks {
            Asks::Password => t(secret, &[]),
            Asks::Keys => match items.get(1).filter(|why| !why.is_empty()) {
                Some(why) => why.clone(),
                None => t("Type them, such as Super+Shift+G", &[]),
            },
            Asks::Files if !self.files.is_empty() => {
                t("Type another, or press Enter to go on", &[])
            }
            Asks::File | Asks::Files if !items.is_empty() => items.join(", "),
            _ => String::new(),
        }
    }

    fn draw(&self, text: &[Line<'static>], width: usize, height: usize) -> Sight {
        let room = width.saturating_sub(GUTTER + 1);
        let mut lines: Vec<Line> = text.to_vec();
        let chosen = self.files.iter().map(|file| cut(file, room));
        lines.extend(chosen.map(|file| inset(Line::from(file))));
        if !lines.is_empty() {
            lines.push(Line::default());
        }
        let secret = self.question.asks == Asks::Password;
        let (shown, at) = match secret {
            true => (String::new(), 0),
            false => self.field.shown(room),
        };
        let cursor = Some((GUTTER + at, lines.len()));
        lines.push(Line::from(vec![Span::raw("> "), bold(shown)]));
        lines.push(Line::default());
        for line in wrap(&self.about(), room) {
            lines.push(inset(Line::from(dim(line))));
        }
        if !self.wrong.is_empty() {
            let wrong = marked(Status::Fail, &self.wrong);
            lines.extend(slab(&wrong, room));
        }
        let names = self.found.iter().flat_map(|found| &found.names);
        lines.extend(names.map(|name| inset(Line::from(cut(name, room)))));
        let scrolls = lines.len() > height;
        lines.truncate(height);
        Sight {
            lines,
            cursor,
            scrolls,
        }
    }

    fn hints(&self) -> Vec<Hint> {
        let mut hints = vec![("Enter", self.verb.to_lowercase())];
        if self.browses() {
            hints.push(hint("Tab", "complete"));
        }
        hints
    }
}

impl Dialog {
    pub fn menu(title: &str, text: &str, items: Vec<(String, String)>) -> Dialog {
        Dialog {
            title: title.to_string(),
            text: text.to_string(),
            leave: String::new(),
            columns: false,
            help: String::new(),
            body: Body::Menu(Menu::new(items)),
        }
    }

    pub fn or(self, leave: &str) -> Dialog {
        Dialog {
            leave: leave.to_string(),
            ..self
        }
    }

    pub fn in_columns(self) -> Dialog {
        Dialog {
            columns: true,
            ..self
        }
    }

    pub fn helped(self, help: &str) -> Dialog {
        Dialog {
            help: plain(help),
            ..self
        }
    }

    pub fn starts(mut self, value: &str) -> Dialog {
        if let Body::Menu(menu) = &mut self.body {
            let same = |item: &(String, String)| item.0 == value;
            menu.at = menu.items.iter().position(same).map_or(0, |at| at + 1);
            let now = menu.at.checked_sub(1);
            if let Some(now) = now.and_then(|at| menu.items.get_mut(at)) {
                now.1 = format!("{}  {}", now.1, t("In use", &[]).to_uppercase());
            }
        }
        self
    }

    pub fn of(question: &Question, verb: &str) -> Dialog {
        let (title, text) = match question.text.contains('\n') {
            true => question.split(),
            false => (question.text.as_str(), ""),
        };
        if question.asks == Asks::Sure {
            let pair = |item: &String| (item.clone(), item.clone());
            let items = question.items.iter().map(pair).collect();
            return Dialog::menu(title, text, items).or(&question.leave);
        }
        let first = match question.asks {
            Asks::Text => question.items.first().map_or("", String::as_str),
            Asks::File | Asks::Folder | Asks::Files => "~/",
            _ => "",
        };
        Dialog {
            title: title.to_string(),
            text: text.to_string(),
            leave: question.leave.clone(),
            columns: false,
            help: String::new(),
            body: Body::Field(Box::new(Entered {
                question: question.clone(),
                field: Field::new(first),
                found: None,
                files: Vec::new(),
                wrong: String::new(),
                verb: verb.to_string(),
            })),
        }
    }

    pub fn refuse(&mut self, why: &str) {
        if let Body::Field(entered) = &mut self.body {
            entered.wrong = why.to_string();
        }
    }

    pub fn press(&mut self, key: &KeyEvent) -> Given {
        if control(key, 'c') {
            return Given::Back;
        }
        match &mut self.body {
            Body::Menu(menu) => menu.press(key),
            Body::Field(entered) => entered.press(key),
        }
    }

    pub fn hints(&self) -> Vec<Hint> {
        match &self.body {
            Body::Menu(menu) => menu.hints(),
            Body::Field(entered) => entered.hints(),
        }
    }

    pub fn leaves(&self) -> String {
        match &self.body {
            Body::Menu(menu) if !menu.typed.is_empty() => t("clear", &[]),
            _ if self.leave.is_empty() => t("go back", &[]),
            _ => self.leave.to_lowercase(),
        }
    }

    pub fn spreads(&self, room: usize) -> bool {
        let mut lines = self.text.lines();
        self.text.contains('\n') && lines.any(|line| wide(line) > room)
    }

    pub fn draw(&mut self, width: usize, height: usize) -> Sight {
        let room = width.saturating_sub(GUTTER + 1);
        let title = wrap(&self.title, room).into_iter();
        let title = title.map(|line| inset(Line::from(bold(line))));
        let mut lines: Vec<Line> = title.collect();
        let help = wrap(&self.help, room).into_iter();
        lines.extend(help.map(|line| inset(Line::from(dim(line)))));
        lines.push(Line::default());
        let text = match self.columns {
            true => columns(&self.text, room),
            false => told(&self.text, room),
        };
        let text: Vec<Line> = text.into_iter().map(inset).collect();
        let left = height.saturating_sub(lines.len());
        let mut sight = match &mut self.body {
            Body::Menu(menu) => menu.draw(&text, leaves(&self.leave), width, left),
            Body::Field(entered) => entered.draw(&text, width, left),
        };
        let above = lines.len();
        lines.append(&mut sight.lines);
        Sight {
            lines,
            cursor: sight.cursor.map(|(x, y)| (x, y + above)),
            scrolls: sight.scrolls,
        }
    }
}
