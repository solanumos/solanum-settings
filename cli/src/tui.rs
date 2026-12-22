mod arrange;
mod code;
mod dialog;
mod entry;
mod field;
mod held;
mod list;
mod pages;
mod paint;
mod press;
mod screen;
mod text;

use std::io;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use settings_core::browse::Found;
use settings_core::job::Key;
use settings_core::model::{Model, Told};
use settings_core::{Settings, aside, desktop};
use solanum_common::words::t;

use crate::{FAILED, said, stop};
use pages::Pages;
use screen::{Bell, Screen};

pub use solanum_common::tui::usable;

const FRAME: Duration = Duration::from_millis(33);
const GRACE: Duration = Duration::from_secs(10);

enum Heard {
    Told(Told),
    Found(Found),
    Lend,
    Returned,
}

struct Loop {
    pages: Pages,
    screen: Screen,
    tell: Sender<Heard>,
    bell: Bell,
    heard: Receiver<Heard>,
    lent: Sender<()>,
    looked: Option<String>,
    drawn: Option<Instant>,
}

fn step_aside(bell: Bell, tell: Sender<Heard>, lent: Receiver<()>) {
    let (tell, lent) = (Mutex::new(tell), Mutex::new(lent));
    aside::on(move |asks| {
        let heard = if asks { Heard::Lend } else { Heard::Returned };
        let sent = tell.lock().unwrap_or_else(PoisonError::into_inner);
        if sent.send(heard).is_err() {
            return;
        }
        drop(sent);
        bell.ring();
        if asks {
            let lent = lent.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = lent.recv();
        }
    });
}

impl Loop {
    fn start(settings: Settings) -> io::Result<Loop> {
        let bell = Bell::new()?;
        let (tell, heard) = mpsc::channel();
        let (lent, lends) = mpsc::channel();
        let screen = Screen::start(bell.clone())?;
        step_aside(bell.clone(), tell.clone(), lends);
        let (send, ring) = (Mutex::new(tell.clone()), bell.clone());
        let model = Model::start(settings, move |told| {
            let send = send.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = send.send(Heard::Told(told));
            drop(send);
            ring.ring();
        });
        Ok(Loop {
            pages: Pages::new(model),
            screen,
            tell,
            bell,
            heard,
            lent,
            looked: None,
            drawn: None,
        })
    }

    fn password(&mut self) -> io::Result<()> {
        self.screen.lend()?;
        let _ = self.lent.send(());
        for heard in self.heard.iter() {
            match heard {
                Heard::Told(told) => self.pages.told(told),
                Heard::Found(found) => self.pages.found(found),
                Heard::Lend => {}
                Heard::Returned => break,
            }
        }
        self.drawn = None;
        self.screen.take_back()
    }

    fn draw(&mut self) -> io::Result<Option<Duration>> {
        let since = self.drawn.map(|drawn| drawn.elapsed());
        if let Some(early) = since.and_then(|since| FRAME.checked_sub(since)) {
            return Ok(Some(early));
        }
        self.pages.tick();
        self.pages.fill();
        self.screen.draw(|frame| self.pages.paint(frame))?;
        self.drawn = Some(Instant::now());
        Ok(self.pages.patience())
    }

    fn look(&mut self) {
        let Some((question, typed)) = self.pages.looks() else {
            self.looked = None;
            return;
        };
        if self.looked.as_ref() == Some(&typed) {
            return;
        }
        self.looked = Some(typed.clone());
        let (tell, bell) = (self.tell.clone(), self.bell.clone());
        thread::spawn(move || {
            let _ = tell.send(Heard::Found(question.find(&typed)));
            bell.ring();
        });
    }

    fn round(&mut self) -> io::Result<bool> {
        self.look();
        let patience = self.draw()?;
        let there = self.screen.wait(patience);
        if !there || stop::signalled() {
            return Ok(false);
        }
        while let Ok(heard) = self.heard.try_recv() {
            match heard {
                Heard::Told(told) => self.pages.told(told),
                Heard::Found(found) => self.pages.found(found),
                Heard::Lend => self.password()?,
                Heard::Returned => {}
            }
        }
        while let Some(key) = self.screen.key()? {
            self.drawn = None;
            self.pages.fill();
            self.pages.press(&key);
            if self.pages.left {
                break;
            }
        }
        Ok(!self.pages.left)
    }
}

fn finish(mut pages: Pages, heard: &Receiver<Heard>, lent: &Sender<()>) {
    if !pages.left {
        pages.flush();
        pages.stop();
    }
    if pages.held.model.working() && !stop::signalled() {
        println!("{}", t("Finishing what you changed", &[]));
    }
    let until = Instant::now() + GRACE;
    while pages.held.model.working() {
        if stop::signalled() && Instant::now() > until {
            return;
        }
        let Ok(heard) = heard.recv_timeout(FRAME) else {
            continue;
        };
        match heard {
            Heard::Lend => drop(lent.send(())),
            Heard::Told(Told::Asked(key, _)) => pages.held.model.answer(&key, None),
            Heard::Told(Told::Done(key, Err(why))) => complain(&pages, &key, &why),
            _ => {}
        }
    }
}

fn complain(pages: &Pages, key: &Key, why: &str) {
    if !stop::signalled() {
        eprintln!("{}: {why}", pages.held.label(key));
    }
}

pub fn open(settings: Settings, page: Option<&str>, row: Option<&str>) -> ExitCode {
    if !desktop::here() {
        desktop::go_without();
    }
    let failed = |error: io::Error| said(FAILED, &t("The screen didn't work: %s", &[&error]));
    let mut all = match Loop::start(settings) {
        Ok(all) => all,
        Err(error) => return failed(error),
    };
    match page {
        Some(page) => all.pages.go(page, row),
        None => all.pages.turn(0),
    }
    let ran = loop {
        match all.round() {
            Ok(true) => {}
            ended => break ended,
        }
    };
    drop(all.screen);
    finish(all.pages, &all.heard, &all.lent);
    stop::pass_on();
    match ran {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => failed(error),
    }
}
