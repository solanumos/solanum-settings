use solanum_common::status::Status;

use crate::whys::plain;

#[derive(Clone, Debug, Default)]
pub struct Said {
    help: String,
    doing: String,
    failed: String,
    unread: String,
    looks: String,
    mark: Option<Status>,
    waiting: bool,
    heads: bool,
}

fn keep<T: PartialEq>(kept: &mut T, new: T) -> bool {
    let changed = *kept != new;
    *kept = new;
    changed
}

impl Said {
    pub fn new(help: &str) -> Said {
        Said {
            help: help.to_string(),
            ..Said::default()
        }
    }

    pub fn head(help: &str) -> Said {
        Said {
            heads: true,
            ..Said::new(help)
        }
    }

    fn fails(&self) -> bool {
        !self.waiting && !self.failed.is_empty()
    }

    pub fn words(&self) -> &str {
        match (self.waiting, self.fails()) {
            (true, _) if !self.doing.is_empty() => &self.doing,
            (_, true) => &self.failed,
            _ if plain(&self.unread) => &self.unread,
            _ if self.heads && self.line().is_some() => "",
            _ => &self.help,
        }
    }

    pub fn line(&self) -> Option<(Status, &str)> {
        let busy = self.waiting && !self.doing.is_empty();
        match (self.unread.as_str(), self.looks.as_str()) {
            _ if busy || self.fails() => None,
            ("", "") => None,
            ("", looks) => Some((Status::Running, looks)),
            (why, _) if plain(why) => None,
            (why, _) => Some((Status::Warn, why)),
        }
    }

    pub fn status(&self) -> Option<Status> {
        match (self.waiting, self.fails()) {
            (true, _) => Some(Status::Running),
            (_, true) => Some(Status::Fail),
            _ => self.mark,
        }
    }

    pub fn waits(&self) -> bool {
        self.waiting
    }

    pub fn describe(&mut self, help: &str) -> bool {
        keep(&mut self.help, help.to_string())
    }

    pub fn mark(&mut self, mark: Option<Status>) -> bool {
        keep(&mut self.mark, mark)
    }

    pub fn unread(&mut self, why: &str) -> bool {
        keep(&mut self.unread, why.to_string())
    }

    pub fn look(&mut self, words: &str) -> bool {
        keep(&mut self.looks, words.to_string())
    }

    pub fn wait(&mut self, words: &str) -> bool {
        keep(&mut self.waiting, true) | keep(&mut self.doing, words.to_string())
    }

    pub fn end(&mut self, failed: &str) -> bool {
        keep(&mut self.waiting, false) | keep(&mut self.failed, failed.to_string())
    }
}
