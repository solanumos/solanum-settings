use std::path::{Path, PathBuf};

use solanum_common::events::{Event, Kind};
use solanum_common::fs;
use solanum_common::words::t;

use crate::job::Call;
use crate::list::{Action, Item};
use crate::own::Live;
use crate::people::{self, PASSWD, Person, STANDARD};
use crate::question::Asks;
use crate::values::{NO, YES};
use crate::{account, picture, root, words};

const GROUP: &str = "/etc/group";
const ADDER: &str = "/usr/sbin/adduser";
const MOST: u64 = 4 << 20;
const CHOOSE: &str = "choose";
const DEMOTE: &str = "demote";

pub const LISTS: &[Live] = &[
    Live {
        name: "accounts.picture",
        here: || true,
        read: || Ok(you()?.and_then(|you| yours(&you)).into_iter().collect()),
        inside: None,
        act: picture_act,
    },
    Live {
        name: "accounts.people",
        here: || Path::new(ADDER).exists(),
        read,
        inside: None,
        act,
    },
];

fn read_file(path: &str) -> Result<String, String> {
    fs::read_text(Path::new(path), MOST)
        .map_err(|error| t("%s couldn't be read: %s", &[&path, &error]))
}

fn is_you(person: &Person) -> bool {
    person.id == unsafe { libc::getuid() }
}

fn you() -> Result<Option<Person>, String> {
    let people = people::people_in(&read_file(PASSWD)?);
    Ok(people.into_iter().find(is_you))
}

fn icon(person: &Person) -> Option<PathBuf> {
    let path = Path::new(picture::ICONS).join(&person.login);
    path.is_file().then_some(path)
}

fn yours(you: &Person) -> Option<Item> {
    let question = t(
        "Remove your picture? The login screen shows your name alone",
        &[],
    );
    let remove = Action::new(people::REMOVE, &t("Remove", &[])).sure(&question);
    let item = Item::new(&you.login, you.label()).picture(&icon(you)?);
    Some(item.does(remove))
}

fn picture_act(call: &Call) -> Result<(), String> {
    if call.action != CHOOSE {
        return root::run(picture::VERB, &[NO]);
    }
    call.busy(&t("Making it a square", &[]));
    let path = words::unfolded(call.text.trim());
    let pixels = picture::squared(Path::new(&path))?;
    call.busy(&t("Putting it on the login screen", &[]));
    root::fed(picture::VERB, &[YES], &picture::pieces(&pixels))
}

fn stepping(action: Action) -> Action {
    Action {
        steps: true,
        ..action
    }
}

fn item(person: &Person, admin: bool) -> Item {
    let you = is_you(person);
    let value = match (you, admin) {
        (true, true) => "You, administrator",
        (true, false) => "You",
        (false, true) => "Administrator",
        (false, false) => "",
    };
    let mut item = Item::new(&person.login, person.label()).now(&t(value, &[]));
    if person.label() != person.login {
        item = item.detail(&person.login);
    }
    item.picture = icon(person);
    if you {
        return item;
    }
    let name = person.label();
    let admin = match admin {
        true => Action::new(DEMOTE, &t("Stop them administering", &[])).sure(&t(
            "Take away %s's right to administer this computer?",
            &[&name],
        )),
        false => Action::new(people::ADMIN, &t("Make an administrator", &[])).sure(&t(
            "Let %s change everything on this computer, and use sudo?",
            &[&name],
        )),
    };
    let password = Action::new(people::PASSWORD, &t("Set a password", &[]));
    let remove = Action::new(people::REMOVE, &t("Remove", &[]));
    [password, admin, remove]
        .into_iter()
        .fold(item, |item, action| item.does(stepping(action)))
}

fn read() -> Result<Vec<Item>, String> {
    let people = people::people_in(&read_file(PASSWD)?);
    let admins = people::admins_in(&read_file(GROUP)?, &people);
    let mut items: Vec<(bool, Item)> = people
        .iter()
        .map(|person| {
            let admin = admins.contains(&person.login);
            (!is_you(person), item(person, admin))
        })
        .collect();
    items.sort_by_key(|(other, item)| (*other, item.label.to_lowercase()));
    Ok(items.into_iter().map(|(_, item)| item).collect())
}

fn skipped(call: &Call) {
    let words = t("Nothing changed", &[]);
    (call.talk.say)(Event::new(Kind::Skip, &words));
}

fn add(call: &Call) -> Result<Option<()>, String> {
    let text = |words: &str| call.ask(Asks::Text, &t(words, &[]), &[]);
    let Some(login) = text("A short name to log in with: small letters, digits, - and _") else {
        return Ok(None);
    };
    people::login_ok(&login)?;
    let Some(name) = text("Their full name, as the login screen shows it; empty shows none") else {
        return Ok(None);
    };
    if !name.is_empty() {
        account::name_ok(&name)?;
    }
    let question = t("May %s administer this computer, with sudo?", &[&login]);
    let kinds = [(STANDARD, "No"), (people::ADMIN, "Yes")];
    let Some(kind) = call.pick(&question, &kinds) else {
        return Ok(None);
    };
    let mut args = vec![login.as_str(), kind];
    args.extend((!name.is_empty()).then_some(name.as_str()));
    root::steps(people::ADD, &args, call.talk).map(Some)
}

fn remove(call: &Call) -> Result<Option<()>, String> {
    let question = t(
        "Remove %s? Their files can stay in /home, for an administrator to open, or be deleted for good.",
        &[&call.item],
    );
    let files = [
        (people::KEEP, "Remove, and keep the files"),
        (people::DELETE, "Remove, and delete the files"),
    ];
    match call.pick(&question, &files) {
        Some(files) => root::steps(people::REMOVE, &[call.item, files], call.talk).map(Some),
        None => Ok(None),
    }
}

fn act(call: &Call) -> Result<(), String> {
    let done = match call.action {
        people::ADD => add(call)?,
        people::REMOVE => remove(call)?,
        people::PASSWORD => Some(root::steps(people::PASSWORD, &[call.item], call.talk)?),
        people::ADMIN | DEMOTE => {
            let on = if call.action == DEMOTE { NO } else { YES };
            Some(root::steps(people::ADMIN, &[call.item, on], call.talk)?)
        }
        other => return Err(t("%s can't %s", &[&call.item, &other])),
    };
    if done.is_none() {
        skipped(call);
    }
    Ok(())
}
