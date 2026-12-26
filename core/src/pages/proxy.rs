use std::io;

use solanum_common::words::t;
use solanum_common::{fs, paths};

use crate::own::Own;
use crate::{here, outside};

const SCHEMA: &str = "org.gnome.system.proxy";
const ENV: &str = "env.d/proxy.sh";
const OFF: &str = "off";
const MANUAL: &str = "manual";

pub const ROWS: &[Own] = &[
    Own {
        name: "network.proxy",
        here: settable,
        get: || {
            let mode = outside::gsettings(SCHEMA, "mode")?;
            Ok(if mode == "none" {
                OFF.to_string()
            } else {
                mode
            })
        },
        set: |mode| {
            let mode = if mode == OFF { "none" } else { mode };
            outside::set_words(SCHEMA, "mode", mode)?;
            tell()
        },
        choices: None,
    },
    Own {
        name: "network.proxy-address",
        here: settable,
        get: address,
        set: set_address,
        choices: None,
    },
    Own {
        name: "network.proxy-skip",
        here: settable,
        get: || skipped().map(|names| names.join(" ")),
        set: set_skipped,
        choices: None,
    },
    Own {
        name: "network.proxy-file",
        here: settable,
        get: || outside::gsettings(SCHEMA, "autoconfig-url"),
        set: |url| {
            file_ok(url)?;
            outside::set_words(SCHEMA, "autoconfig-url", url)
        },
        choices: None,
    },
];

fn settable() -> bool {
    here::on_path("gsettings")
}

fn all(text: &str, marks: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || marks.contains(letter))
}

fn web(url: &str) -> bool {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"));
    rest.is_some_and(|rest| all(rest, "._~:/?#@!$&()*+,;=%[]-"))
}

pub fn file_ok(url: &str) -> Result<(), String> {
    let words = "This isn't a web address, such as http://proxy.example.com/proxy.pac";
    match url.is_empty() || web(url) {
        true => Ok(()),
        false => Err(t(words, &[])),
    }
}

fn part(kind: &str) -> String {
    format!("{SCHEMA}.{kind}")
}

fn address() -> Result<String, String> {
    let host = outside::gsettings(&part("http"), "host")?;
    let port = outside::gsettings(&part("http"), "port")?;
    Ok(match host.as_str() {
        "" => String::new(),
        host if host.contains(':') => format!("[{host}]:{port}"),
        host => format!("{host}:{port}"),
    })
}

fn split(address: &str) -> Option<(&str, &str)> {
    let (host, port) = address.rsplit_once(':')?;
    let inside = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'));
    let host = match inside {
        Some(inside) => Some(inside).filter(|inside| all(inside, ":")),
        None => Some(host).filter(|host| all(host, ".-")),
    };
    let number = port.parse::<u16>().ok().filter(|number| *number > 0);
    number.and(host).map(|host| (host, port))
}

pub fn address_ok(address: &str) -> Result<(), String> {
    let words = "This isn't a name and a port, such as proxy.example.com:8080";
    match address.is_empty() || split(address).is_some() {
        true => Ok(()),
        false => Err(t(words, &[])),
    }
}

fn set_address(address: &str) -> Result<(), String> {
    address_ok(address)?;
    let (host, port) = split(address).unwrap_or(("", "0"));
    for kind in ["http", "https"] {
        outside::set_words(&part(kind), "host", host)?;
        outside::set_gsettings(&part(kind), "port", port)?;
    }
    tell()
}

fn skipped() -> Result<Vec<String>, String> {
    let text = outside::gsettings(SCHEMA, "ignore-hosts")?;
    let text = text.trim_start_matches("@as").trim();
    let names = text.trim_matches(['[', ']']).split(',');
    let names = names.map(|name| name.trim().trim_matches('\'').to_string());
    Ok(names.filter(|name| !name.is_empty()).collect())
}

pub fn skip_ok(names: &str) -> Result<(), String> {
    let odd = names.split_whitespace().find(|name| !all(name, ".:*/_-"));
    match odd {
        Some(odd) => Err(t("%s isn't a name or an address", &[&odd])),
        None => Ok(()),
    }
}

fn set_skipped(names: &str) -> Result<(), String> {
    skip_ok(names)?;
    let names = names.split_whitespace();
    let quoted: Vec<String> = names.map(|name| format!("'{name}'")).collect();
    let list = format!("@as [{}]", quoted.join(", "));
    outside::set_gsettings(SCHEMA, "ignore-hosts", &list)?;
    tell()
}

fn tell() -> Result<(), String> {
    let path = paths::yours(ENV);
    let failed = |error: io::Error| t("%s couldn't be changed: %s", &[&path.display(), &error]);
    let address = address()?;
    if outside::gsettings(SCHEMA, "mode")? != MANUAL || address.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failed(error)),
            _ => Ok(()),
        };
    }
    let mut lines = String::new();
    for (name, value) in [
        ("http_proxy", format!("http://{address}")),
        ("https_proxy", format!("http://{address}")),
        ("no_proxy", skipped()?.join(",")),
    ] {
        for name in [name.to_string(), name.to_uppercase()] {
            lines.push_str(&format!("{name}=\"{value}\"\n"));
        }
    }
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    folder
        .and_then(|()| fs::write(&path, lines.as_bytes()))
        .map_err(failed)
}
