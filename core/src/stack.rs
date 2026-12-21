const PERMIT: &str = "pam_permit.so";
const DENY: &str = "pam_deny.so";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    Yes,
    No,
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Ok,
    Done,
    Bad,
    Die,
    Ignore,
    Skip(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    pub name: String,
    pub args: Vec<String>,
    yes: Action,
    no: Action,
    ignore: Action,
}

fn action(word: &str) -> Option<Action> {
    Some(match word {
        "ok" => Action::Ok,
        "done" => Action::Done,
        "bad" => Action::Bad,
        "die" => Action::Die,
        "ignore" => Action::Ignore,
        number => Action::Skip(number.parse().ok().filter(|skipped| *skipped > 0)?),
    })
}

fn actions(control: &str) -> Option<[Action; 3]> {
    let known = match control {
        "required" => [Action::Ok, Action::Bad, Action::Ignore],
        "requisite" => [Action::Ok, Action::Die, Action::Ignore],
        "sufficient" => [Action::Done, Action::Ignore, Action::Ignore],
        "optional" => [Action::Ok, Action::Ignore, Action::Ignore],
        _ => {
            let words = control.strip_prefix('[')?.strip_suffix(']')?;
            let pairs: Option<Vec<(&str, Action)>> = words
                .split_whitespace()
                .map(|pair| {
                    let (key, word) = pair.split_once('=')?;
                    Some((key, action(word)?))
                })
                .collect();
            let pairs = pairs?;
            let of = |key: &str| {
                let found = pairs.iter().rev().find(|(own, _)| *own == key);
                found.map(|(_, action)| *action)
            };
            let usual = of("default").unwrap_or(Action::Bad);
            ["success", "auth_err", "ignore"].map(|key| of(key).unwrap_or(usual))
        }
    };
    Some(known)
}

fn module(line: &str) -> Option<Module> {
    let rest = line.trim_start_matches('-').strip_prefix("auth")?;
    let rest = rest
        .strip_prefix(char::is_whitespace)
        .map(str::trim_start)?;
    let end = match rest.starts_with('[') {
        true => rest.find(']')? + 1,
        false => rest.find(char::is_whitespace)?,
    };
    let (control, rest) = rest.split_at(end);
    let [yes, no, ignore] = actions(control)?;
    let mut words = rest.split_whitespace().map(str::to_string);
    let name = words.next()?;
    Some(Module {
        name: name.rsplit('/').next().unwrap_or(&name).to_string(),
        args: words.collect(),
        yes,
        no,
        ignore,
    })
}

pub fn modules(text: &str) -> Option<Vec<Module>> {
    let whole = text.replace("\\\n", " ");
    let lines = whole.lines().map(|line| {
        let line = line.split('#').next().unwrap_or_default();
        line.trim()
    });
    lines.filter(|line| !line.is_empty()).map(module).collect()
}

pub fn lets_in(modules: &[Module], said: &dyn Fn(&Module) -> Said) -> bool {
    let (mut good, mut bad) = (false, false);
    let mut at = 0;
    while let Some(module) = modules.get(at) {
        at += 1;
        let action = match (module.name.as_str(), said(module)) {
            (PERMIT, _) | (_, Said::Yes) if module.name != DENY => module.yes,
            (_, Said::Ignore) if module.name != DENY => module.ignore,
            _ => module.no,
        };
        match action {
            Action::Ignore => {}
            Action::Ok | Action::Done => {
                good |= !bad;
                if action == Action::Done && !bad {
                    return true;
                }
            }
            Action::Bad => bad = true,
            Action::Die => return false,
            Action::Skip(skipped) if at + skipped <= modules.len() => at += skipped,
            Action::Skip(_) => bad = true,
        }
    }
    good && !bad
}
