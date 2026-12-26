use std::collections::VecDeque;

use solanum_common::events::{Event, Kind};
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::job::progress;
use crate::list::status;

pub const SHOWN: usize = 10;
const KEPT: usize = 6;
const SAID: usize = 60;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Steps {
    pub steps: Vec<(Option<Status>, String)>,
    pub progress: Option<(String, u64, u64)>,
    pub said: Vec<String>,
    pub lines: VecDeque<String>,
    pub told: bool,
}

pub fn missed(event: &Event) -> bool {
    matches!(event.kind, Kind::Fail | Kind::Skip) && event.items.is_empty()
}

impl Steps {
    fn finish(&mut self, status: Status) {
        let running = |step: &&mut (Option<Status>, String)| step.0 == Some(Status::Running);
        if let Some(step) = self.steps.iter_mut().rev().find(running) {
            step.0 = Some(status);
        }
    }

    fn step(&mut self, before: Status, status: Status, text: &str) {
        self.finish(before);
        self.progress = None;
        self.steps.push((Some(status), text.to_string()));
    }

    pub fn hear(&mut self, event: &Event) {
        let text = event.text.as_str();
        match event.kind {
            Kind::Busy => self.step(Status::Pass, Status::Running, text),
            Kind::Ok => self.step(Status::Pass, Status::Pass, text),
            Kind::Warn => self.step(Status::Warn, Status::Warn, text),
            Kind::Fail => self.step(Status::Fail, Status::Fail, text),
            Kind::Skip => self.step(Status::NotRun, Status::NotRun, text),
            Kind::Done if text.is_empty() => self.finish(Status::Pass),
            Kind::Done => self.step(Status::Pass, Status::Pass, text),
            Kind::Rule => self.steps.push((None, text.to_string())),
            Kind::Result => {
                let word = event.items.last().map_or("", String::as_str);
                self.steps.push((status(word), text.to_string()));
                self.told = true;
            }
            Kind::Progress => {
                self.progress = Some((text.to_string(), event.done, event.total));
            }
            Kind::Text => {
                let room = SAID.saturating_sub(self.said.len());
                self.said
                    .extend(text.lines().take(room).map(str::to_string));
            }
            Kind::Note | Kind::Log => {
                self.lines.extend(text.lines().map(str::to_string));
                let extra = self.lines.len().saturating_sub(KEPT);
                self.lines.drain(..extra);
            }
            Kind::Choose | Kind::Input | Kind::Password => {}
        }
    }

    pub fn part(&self) -> Option<f64> {
        let (_, done, total) = self.progress.as_ref()?;
        (*total > 0).then(|| *done as f64 / *total as f64)
    }

    pub fn doing(&self) -> String {
        match &self.progress {
            Some((text, done, total)) if *total > 0 => {
                return progress(text, *done, *total);
            }
            Some((text, ..)) => return text.clone(),
            None => {}
        }
        let running = |step: &&(Option<Status>, String)| step.0 == Some(Status::Running);
        let last = self.steps.iter().rev().find(running);
        last.map_or(String::new(), |(_, text)| text.clone())
    }

    pub fn earlier(&self, said: &str) -> &[(Option<Status>, String)] {
        match self.steps.split_last() {
            Some(((_, text), before)) if said.starts_with(text.as_str()) => before,
            _ => &self.steps,
        }
    }

    pub fn end(&mut self, done: &Result<(), String>) {
        self.progress = None;
        let failed = |step: &(Option<Status>, String)| step.0 == Some(Status::Fail);
        match done {
            Ok(()) => self.finish(Status::Pass),
            Err(why) if !self.steps.iter().any(failed) => {
                self.step(Status::Fail, Status::Fail, why);
            }
            Err(_) => self.finish(Status::Fail),
        }
    }

    pub fn outcome(&self, done: &Result<(), String>) -> (Status, String) {
        let last = self.steps.last();
        match (done, last) {
            (Err(why), _) => (Status::Fail, why.clone()),
            (_, Some((Some(status @ (Status::NotRun | Status::Warn)), text))) => {
                (*status, text.clone())
            }
            (_, Some((Some(_), text))) => (Status::Pass, text.clone()),
            _ => (Status::Pass, t("Finished", &[])),
        }
    }
}
