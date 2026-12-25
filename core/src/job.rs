use std::io;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use solanum_common::events::{Ending, Event, Events, Kind};
use solanum_common::privilege::{DISMISSED, NOT_ALLOWED};
use solanum_common::run::{Limit, Output};
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::aside;
use crate::list::{ID, SET, TEXT, status};
use crate::outside;
use crate::question::{Asks, Question};

pub const SLOW: Duration = Duration::from_millis(400);
pub const READ: Duration = Duration::from_secs(4);
const TICK: Duration = Duration::from_millis(100);
const LONGEST: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const WHOLE: u64 = 100;
const PATIENCE: u64 = 10 * 60;
const DEAF: &str = r#"exec "$@" </dev/null"#;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Row(String),
    Item(String, String),
    Inside(String, String, String),
}

impl Key {
    pub fn sets(&self) -> &str {
        match self {
            Key::Inside(_, _, name) => name,
            _ => SET,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Code {
    pub title: String,
    pub words: Vec<(String, String)>,
    pub rows: Vec<String>,
}

pub struct Talk<'a> {
    pub say: &'a dyn Fn(Event),
    pub show: &'a dyn Fn(Code),
    pub ask: &'a dyn Fn(&Question) -> Option<String>,
    pub stopped: &'a dyn Fn() -> bool,
}

pub struct Call<'a> {
    pub item: &'a str,
    pub action: &'a str,
    pub text: &'a str,
    pub talk: &'a Talk<'a>,
}

impl Call<'_> {
    pub fn busy(&self, words: &str) {
        (self.talk.say)(Event::new(Kind::Busy, words));
    }

    pub fn ask(&self, asks: Asks, text: &str, items: &[&str]) -> Option<String> {
        (self.talk.ask)(&asks.question(text, items))
    }

    pub fn pick<'v>(&self, text: &str, choices: &[(&'v str, &str)]) -> Option<&'v str> {
        let words: Vec<String> = choices.iter().map(|(_, word)| t(word, &[])).collect();
        let items: Vec<&str> = words.iter().map(String::as_str).collect();
        let answer = self.ask(Asks::Sure, text, &items)?;
        let at = words.iter().position(|word| *word == answer)?;
        Some(choices[at].0)
    }
}

pub fn words(run: &[String], id: &str, text: &str) -> Result<Vec<String>, String> {
    let mut ended = false;
    let mut made = Vec::with_capacity(run.len());
    for arg in run {
        let given = match arg.as_str() {
            ID => id,
            TEXT => text,
            plain => {
                ended |= plain == "--";
                made.push(plain.to_string());
                continue;
            }
        };
        if given.contains('\0') || (given.starts_with('-') && !ended) {
            return Err(t("%s can't be given to %s", &[&given, &run[0]]));
        }
        made.push(given.to_string());
    }
    Ok(made)
}

pub fn reason(event: &Event) -> Option<&str> {
    let last = event.items.last().map_or("", String::as_str);
    let failing = event.kind == Kind::Result && status(last) == Some(Status::Fail);
    (event.kind == Kind::Fail || failing).then_some(event.text.as_str())
}

pub fn progress(text: &str, done: u64, total: u64) -> String {
    match total {
        WHOLE => t("%s, %s%%", &[&text, &done]),
        _ => t("%s, %s of %s", &[&text, &done, &total]),
    }
}

pub fn doing(event: &Event) -> String {
    match event.kind {
        Kind::Progress if event.total > 0 => progress(&event.text, event.done, event.total),
        _ => event.text.clone(),
    }
}

pub fn leaving() -> (String, String) {
    let question = "Close Settings? What's running stops, perhaps halfway.";
    (t(question, &[]), t("Stop it and close", &[]))
}

pub(crate) fn ended(ending: &Ending) -> String {
    match ending.code {
        Some(DISMISSED | NOT_ALLOWED) => t("No administrator allowed it, so nothing changed", &[]),
        _ => {
            let last = outside::last(&ending.errors);
            if last.is_empty() {
                ending.to_string()
            } else {
                last
            }
        }
    }
}

pub fn steps(command: &[String], talk: &Talk) -> Result<(), String> {
    let args: Vec<&str> = command[1..].iter().map(String::as_str).collect();
    let events = Events::spawn(&command[0], &args, LONGEST)
        .map_err(|error| t("%s didn't start: %s", &[&command[0], &error]))?;
    follow(events, talk)
}

pub fn follow(mut events: Events, talk: &Talk) -> Result<(), String> {
    let (mut stopping, mut failed, mut last) = (false, None, None);
    while !events.ended() {
        if !stopping && (talk.stopped)() {
            stopping = true;
            events.stop();
        }
        let Some(event) = events.wait(TICK) else {
            aside::lend(events.id());
            continue;
        };
        if event.kind.asks() {
            let answer = match stopping {
                true => None,
                false => (talk.ask)(&Question::from(event)),
            };
            stopping |= answer.is_none();
            match answer {
                Some(answer) => {
                    let _ = events.answer(&answer);
                }
                None => events.stop(),
            }
            continue;
        }
        if let Some(why) = reason(&event) {
            failed = Some(why.to_string());
        }
        last = Some(event.kind);
        (talk.say)(event);
    }
    let ending = events.end();
    if ending.ok() {
        return Ok(());
    }
    match failed {
        Some(why) => Err(why),
        None if last == Some(Kind::Skip) => Ok(()),
        None if stopping && (ending.left || ending.signal.is_some()) => {
            let words = "It didn't stop in time, so what it began may still finish";
            (talk.say)(Event::new(Kind::Warn, &t(words, &[])));
            Ok(())
        }
        None if stopping => {
            (talk.say)(Event::new(Kind::Skip, &t("Stopped", &[])));
            Ok(())
        }
        None => Err(ended(&ending)),
    }
}

pub fn unless_stopped<T: Send + 'static>(
    stopped: &dyn Fn() -> bool,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || send.send(work()));
    loop {
        match receive.recv_timeout(TICK) {
            Err(RecvTimeoutError::Timeout) if !stopped() => {}
            done => return done.ok(),
        }
    }
}

fn lent(command: &[String]) -> io::Result<Output> {
    let mut args = vec!["-c", DEAF, "sh"];
    args.extend(command.iter().map(String::as_str));
    let mut events = Events::spawn("sh", &args, Duration::from_secs(PATIENCE))?;
    while !events.ended() {
        if events.wait(TICK).is_none() {
            aside::lend(events.id());
        }
    }
    let ending = events.end();
    Ok(Output {
        code: ending.code,
        signal: ending.signal,
        timed_out: ending.timed_out,
        stderr: ending.errors.into_bytes(),
        ..Output::default()
    })
}

pub fn plain(command: &[String], secret: Option<&str>) -> Result<(), String> {
    let limit = Limit::secs(PATIENCE);
    let output = match secret {
        Some(secret) => limit
            .feed(format!("{secret}\n"))
            .capture(&command[0], &command[1..]),
        None if aside::here() => lent(command),
        None => limit.capture(&command[0], &command[1..]),
    };
    let output = output.map_err(|error| t("%s didn't start: %s", &[&command[0], &error]))?;
    if output.ok() {
        Ok(())
    } else {
        Err(outside::why(&command[0], &output))
    }
}
