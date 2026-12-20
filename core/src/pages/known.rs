use serde_json::Value;
use solanum_common::events::{Event, Kind};
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::here::on_path;
use crate::job::{self, Call, Code};
use crate::json;
use crate::list::{Action, Item};
use crate::outside;

const WIFI: &str = "solanum-wifi";
const CABLE: &str = "cable";
const MINUTE: u64 = 60;
const SHARE: &str = "A phone's camera joins from this code. It holds the password, so show it only to people you'd tell";
const UNPROVEN: &str =
    "Check its certificate? Without it, another network with this name could read your password";
const ADDRESS: &str = "Such as 192.168.1.50/24 192.168.1.1, or nothing for the network's own";
const SERVERS: &str = "Such as 9.9.9.9, 1.1.1.1, or nothing for the network's own";
const PRIVATE: &str = "Fixed and changing hide the Wi-Fi card's own address from the network";

pub fn here() -> bool {
    on_path(WIFI)
}

fn run(args: &[&str]) -> Result<(), String> {
    job::plain(&json::command(WIFI, args), None)
}

fn steps(call: &Call, args: &[&str]) -> Result<(), String> {
    job::steps(&json::command(WIFI, args), call.talk)
}

fn choices(all: &[(&str, &str)]) -> Vec<(String, String)> {
    let pair = |(value, label): &(&str, &str)| (value.to_string(), t(label, &[]));
    all.iter().map(pair).collect()
}

fn yes(value: &Value) -> bool {
    value == true
}

fn shared() -> Item {
    Item::new("code", &t("Share with a code", &[]))
        .detail(&t(SHARE, &[]))
        .does(Action::new("code", &t("Show", &[])))
}

fn metered(about: &Value) -> Item {
    let all = [("auto", "The network says"), ("on", "On"), ("off", "Off")];
    let now = json::text(&about["metered"]);
    let item = Item::choice("metered", &t("Metered", &[]), choices(&all), &now);
    item.detail(&t("On a metered network the automatic updates wait", &[]))
}

fn private(about: &Value) -> Item {
    let all = [("off", "Off"), ("fixed", "Fixed"), ("changing", "Changing")];
    let now = json::text(&about["private"]);
    let item = Item::choice("private", &t("Private address", &[]), choices(&all), &now);
    item.detail(&t(PRIVATE, &[]))
}

fn typed(id: &str, label: &str, value: &str, help: &str) -> Item {
    Item::words(id, &t(label, &[]), value).detail(&t(help, &[]))
}

fn login(user: &str) -> Item {
    if user.is_empty() {
        let question = t("Your username on the cable", &[]);
        let sign_in = Action::new("sign-in", &t("Set up", &[])).text(&question, "");
        return Item::new("login", &t("Sign in with a username", &[])).does(sign_in);
    }
    let stop = Action::new("sign-out", &t("Stop", &[]));
    Item::new("login", &t("Signs in as %s", &[&user])).does(stop)
}

fn now(facts: &Value) -> Option<Item> {
    let facts = facts.as_array()?.iter();
    let fact = |fact: &Value| {
        let (label, value) = (json::text(&fact["label"]), json::text(&fact["value"]));
        format!("{label} {value}")
    };
    let facts: Vec<String> = facts.map(fact).collect();
    (!facts.is_empty()).then(|| Item::new("now", &t("Now", &[])).detail(&facts.join("; ")))
}

pub fn settings(id: &str) -> Result<Vec<Item>, String> {
    let about = json::from(WIFI, &["details", id, "--json"])?;
    let wifi = about["kind"] == "wifi";
    let itself = t("Join by itself", &[]);
    let mut items = vec![Item::toggle("auto", &itself, yes(&about["auto"]))];
    if yes(&about["shareable"]) {
        items.push(shared());
    }
    items.push(metered(&about));
    if wifi {
        let priority = json::text(&about["priority"]);
        let help = "With several in range, the highest is joined";
        items.push(private(&about));
        items.push(typed("priority", "Priority", &priority, help));
    }
    let address = [json::text(&about["address"]), json::text(&about["router"])].join(" ");
    let (servers, domains) = (json::text(&about["dns"]), json::text(&about["search"]));
    let inside = "Short names are looked up inside these";
    items.push(typed("address", "Address", address.trim(), ADDRESS));
    items.push(typed("dns", "DNS servers", &servers, SERVERS));
    items.push(typed("search", "Search domains", &domains, inside));
    if !wifi {
        items.push(login(&json::text(&about["login"])));
    }
    items.extend(now(&about["facts"]));
    Ok(items)
}

fn code(call: &Call, id: &str) -> Result<(), String> {
    let found = json::from(WIFI, &["code", id, "--json"])?;
    (call.talk.show)(Code {
        title: json::text(&found["name"]),
        words: Vec::new(),
        rows: json::texts(&found["code"]),
    });
    Ok(())
}

pub fn sign_in(call: &Call, name: &str) -> Result<(), String> {
    let kinds = [("peap", "PEAP"), ("ttls", "TTLS")];
    let Some(kind) = call.pick(&t("The kind of sign-in", &[]), &kinds) else {
        return Ok(());
    };
    let safety = [("checked", "Check it"), ("unchecked", "Don't check it")];
    let Some(checked) = call.pick(&t(UNPROVEN, &[]), &safety) else {
        return Ok(());
    };
    let mut args = vec!["sign-in", name, call.text, kind];
    if checked == "unchecked" {
        args.push(checked);
    }
    args.push("--events");
    steps(call, &args)
}

pub fn join_hidden(call: &Call) -> Result<(), String> {
    steps(call, &["hidden", call.text, "--events"])
}

pub fn act(call: &Call, id: &str) -> Result<(), String> {
    match call.action {
        "code" => return code(call, id),
        "sign-in" => return sign_in(call, CABLE),
        "sign-out" => return steps(call, &["sign-out", "--events"]),
        _ => {}
    }
    let value = match (call.text, call.action) {
        ("", "priority") => "0",
        ("", "search") => "none",
        ("", _) => "auto",
        (text, _) => text,
    };
    run(&["set", id, call.action, value])
}

pub fn cable() -> Result<Vec<Item>, String> {
    settings(CABLE)
}

pub fn act_on_cable(call: &Call) -> Result<(), String> {
    act(call, CABLE)
}

fn found(call: &Call, one: &Value) -> bool {
    let (text, fix) = (json::text(&one["text"]), json::text(&one["fix"]));
    let words = match fix.as_str() {
        "" => text,
        fix => format!("{text}. {fix}"),
    };
    let kind = match one["status"].as_str() {
        Some("pass") => Kind::Ok,
        Some("warn") => Kind::Warn,
        Some("fail") => Kind::Fail,
        _ => Kind::Skip,
    };
    (call.talk.say)(Event::new(kind, &words));
    matches!(kind, Kind::Warn | Kind::Fail)
}

pub fn check(call: &Call) -> Result<(), String> {
    call.busy(&t("Checking", &[]));
    let output = Limit::secs(MINUTE)
        .capture(WIFI, &["check", "--json"])
        .map_err(|error| t("%s didn't run: %s", &[&WIFI, &error]))?;
    let told: Value =
        serde_json::from_slice(&output.stdout).map_err(|_| outside::why(WIFI, &output))?;
    let all = told["findings"].as_array().into_iter().flatten();
    let mut wrong = 0;
    for one in all {
        wrong += usize::from(found(call, one));
    }
    let (kind, words) = match wrong {
        0 => (Kind::Done, t("The connection works", &[])),
        1 => (Kind::Warn, t("1 thing to look at", &[])),
        many => (Kind::Warn, t("%s things to look at", &[&many])),
    };
    (call.talk.say)(Event::new(kind, &words));
    Ok(())
}
