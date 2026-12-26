use crate::job::Key;

#[derive(Clone, Debug, Default)]
pub struct Sent {
    to: Option<(Key, String)>,
    text: String,
    why: String,
}

impl Sent {
    pub fn new(key: &Key, action: &str, text: &str) -> Sent {
        Sent {
            to: Some((key.clone(), action.to_string())),
            text: text.to_string(),
            why: String::new(),
        }
    }

    pub fn done(&mut self, key: &Key, done: &Result<(), String>) {
        if self.to.as_ref().is_none_or(|(to, _)| to != key) {
            return;
        }
        match done {
            Ok(()) => *self = Sent::default(),
            Err(why) => self.why.clone_from(why),
        }
    }

    pub fn refused(&self, key: &Key, action: &str) -> Option<(&str, &str)> {
        let same = |(to, name): &(Key, String)| to == key && name == action;
        let refused = self.to.as_ref().is_some_and(same) && !self.why.is_empty();
        refused.then_some((self.text.as_str(), self.why.as_str()))
    }
}
