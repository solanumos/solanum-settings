use std::path::Path;

use solanum_common::fs;

const MAIN: &str = "etc/ssh/sshd_config";
const MORE: &str = "etc/ssh/sshd_config.d";
const ENDING: &str = "conf";
const YES: &str = "yes";
const ANY: &str = "any";
const PASSWORDS: [&str; 3] = [
    "passwordauthentication",
    "kbdinteractiveauthentication",
    "challengeresponseauthentication",
];
const TYPED: [&str; 2] = ["password", "keyboard-interactive"];
const MOST: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub file: String,
    pub line: usize,
    pub words: String,
}

pub fn value<'a>(said: &'a str, key: &str) -> &'a str {
    let lines = said.lines().filter_map(|line| line.split_once(' '));
    let mut found = lines.filter(|(own, _)| own.eq_ignore_ascii_case(key));
    found.next().map_or("", |(_, value)| value.trim())
}

pub fn shut(said: &str) -> bool {
    PASSWORDS[..2].iter().all(|key| value(said, key) == "no")
}

pub fn lets_passwords_in(said: &str) -> bool {
    let typed = |method: &str| {
        let name = method.split(':').next().unwrap_or_default();
        TYPED.contains(&name)
    };
    let methods = value(said, "authenticationmethods");
    let alone = ["", ANY].contains(&methods)
        || methods
            .split_whitespace()
            .any(|list| list.split(',').all(typed));
    alone && PASSWORDS[..2].iter().any(|key| value(said, key) == YES)
}

fn pair(line: &str) -> Option<(String, &str)> {
    let line = line.trim();
    let (key, value) = line.split_once(|letter: char| letter.is_whitespace() || letter == '=')?;
    let value = value.trim_start_matches(|letter: char| letter.is_whitespace() || letter == '=');
    Some((key.to_lowercase(), value.trim().trim_matches('"')))
}

fn yes(value: &str) -> bool {
    let word = value.split_whitespace().next().unwrap_or_default();
    word.trim_matches('"').eq_ignore_ascii_case(YES)
}

pub fn blocks_in(file: &str, text: &str) -> Vec<Block> {
    let (mut open, mut found): (Option<Block>, Vec<Block>) = (None, Vec::new());
    for (at, line) in text.lines().enumerate() {
        let Some((key, value)) = pair(line) else {
            continue;
        };
        if key == "match" {
            open = Some(Block {
                file: file.to_string(),
                line: at + 1,
                words: value.to_string(),
            });
        } else if PASSWORDS.contains(&key.as_str()) && yes(value) {
            found.extend(open.take());
        }
    }
    found
}

pub fn blocks(root: &Path) -> Vec<Block> {
    let more = std::fs::read_dir(root.join(MORE)).into_iter().flatten();
    let more = more.flatten().map(|entry| entry.path());
    let mut files: Vec<_> = more
        .filter(|path| path.extension().is_some_and(|ending| ending == ENDING))
        .collect();
    files.sort();
    files.push(root.join(MAIN));
    let blocks = files.iter().map(|path| {
        let text = fs::read_text(path, MOST).unwrap_or_default();
        let shown = path.strip_prefix(root).unwrap_or(path);
        blocks_in(&format!("/{}", shown.display()), &text)
    });
    blocks.flatten().collect()
}
