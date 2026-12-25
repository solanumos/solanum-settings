#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Order {
    pub lines: Vec<Vec<String>>,
    pub off: Vec<String>,
    rest: String,
}

impl Order {
    pub fn new(value: &str, lines: usize, names: &[&str]) -> Order {
        let mut parts = value.splitn(lines.max(1) + 1, '|');
        let mut read = || -> Vec<String> {
            let part = parts.next().unwrap_or_default();
            part.split_whitespace().map(str::to_string).collect()
        };
        let lines: Vec<Vec<String>> = (0..lines.max(1)).map(|_| read()).collect();
        let on = |name: &&str| lines.iter().flatten().any(|each| each == name);
        let off = names.iter().filter(|name| !on(name));
        let off = off.map(|name| name.to_string()).collect();
        let rest = parts.next().map(|rest| format!("|{rest}"));
        let rest = rest.unwrap_or_default();
        Order { lines, off, rest }
    }

    pub fn value(&self) -> String {
        let lines: Vec<String> = self.lines.iter().map(|names| names.join(" ")).collect();
        lines.join("|") + &self.rest
    }

    pub fn place(&self, name: &str) -> Option<(usize, usize)> {
        let lines = self.lines.iter().enumerate();
        let mut found = lines.filter_map(|(line, names)| {
            let at = names.iter().position(|each| each == name)?;
            Some((line, at))
        });
        found.next()
    }

    pub fn off(&mut self, name: &str) {
        if let Some((line, at)) = self.place(name) {
            let name = self.lines[line].remove(at);
            self.off.insert(0, name);
        }
    }

    pub fn shift(&mut self, name: &str, by: isize) {
        let Some((line, at)) = self.place(name) else {
            let at = self.off.iter().position(|each| each == name);
            if let (Some(at), true, Some(last)) = (at, by < 0, self.lines.last_mut()) {
                last.push(self.off.remove(at));
            }
            return;
        };
        let last = self.lines[line].len() - 1;
        match by < 0 {
            true if at > 0 => self.lines[line].swap(at, at - 1),
            false if at < last => self.lines[line].swap(at, at + 1),
            true if line > 0 => {
                let name = self.lines[line].remove(at);
                self.lines[line - 1].push(name);
            }
            false if line + 1 < self.lines.len() => {
                let name = self.lines[line].remove(at);
                self.lines[line + 1].insert(0, name);
            }
            true => {}
            false => self.off(name),
        }
    }
}

pub fn placed(before: &str, value: &str, hidden: &[&str]) -> String {
    let split = |text: &str| -> Vec<Vec<String>> {
        let line = |line: &str| line.split_whitespace().map(str::to_string).collect();
        text.split('|').map(line).collect()
    };
    let mut lines = split(value);
    for (at, names) in split(before).iter().enumerate() {
        for (place, name) in names.iter().enumerate() {
            let there = lines.iter().flatten().any(|each| each == name);
            let Some(line) = lines.get_mut(at).filter(|_| !there) else {
                continue;
            };
            if hidden.contains(&name.as_str()) {
                let after = names[..place].iter().rev();
                let mut after = after.filter_map(|name| line.iter().position(|each| each == name));
                line.insert(after.next().map_or(0, |at| at + 1), name.clone());
            }
        }
    }
    let lines: Vec<String> = lines.iter().map(|line| line.join(" ")).collect();
    lines.join("|")
}
