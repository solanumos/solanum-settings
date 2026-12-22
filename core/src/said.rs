use solanum_common::status::Status;

#[derive(Clone, Debug, Default)]
pub struct Said {
    help: String,
    doing: String,
    failed: String,
    unread: String,
    mark: Option<Status>,
    waiting: bool,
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

    fn fails(&self) -> bool {
        !self.waiting && !self.failed.is_empty()
    }

    pub fn words(&self) -> &str {
        match (self.waiting, self.fails()) {
            (true, _) if !self.doing.is_empty() => &self.doing,
            (_, true) => &self.failed,
            _ if !self.unread.is_empty() => &self.unread,
            _ => &self.help,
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

    pub fn wait(&mut self, words: &str) -> bool {
        keep(&mut self.waiting, true) | keep(&mut self.doing, words.to_string())
    }

    pub fn end(&mut self, failed: &str) -> bool {
        keep(&mut self.waiting, false) | keep(&mut self.failed, failed.to_string())
    }
}
