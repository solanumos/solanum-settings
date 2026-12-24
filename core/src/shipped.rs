use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use solanum_common::fs;
use solanum_common::run::Limit;
use solanum_common::words::t;

const PROGRAM: &str = "dpkg-query";
const OURS: &str = "solanum*";
const START: &str = "solanum";
const LIBRARY: &str = "lib";
const DOCS: &str = "/usr/share/doc";
const COPYRIGHT: &str = "copyright";
const CREDITS: [&str; 2] = ["CREDITS.md", "CREDITS"];
const GPL: &str = "GNU GENERAL PUBLIC LICENSE";
const END: &str = "why-not-lgpl.html";
const MOST: u64 = 8 << 20;
const LISTED: usize = 32 << 20;
const PATIENCE: u64 = 60;
const LONGEST: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub words: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub holder: String,
    pub what: String,
    pub license: String,
}

fn asked(args: &[&str]) -> Result<String, String> {
    let output = Limit::secs(PATIENCE)
        .most(LISTED)
        .english()
        .capture(PROGRAM, args)
        .map_err(|error| t("%s didn't run: %s", &[&PROGRAM, &error]))?;
    match output.timed_out || output.cut_short {
        true => Err(t("%s took too long", &[&PROGRAM])),
        false => Ok(output.text()),
    }
}

pub fn packages_in(listed: &str) -> Vec<Package> {
    let package = |line: &str| {
        let mut fields = line.split('\t');
        let installed = fields.next()?.starts_with("ii");
        let package = Package {
            name: fields.next()?.to_string(),
            version: fields.next()?.to_string(),
            words: fields.next()?.to_string(),
        };
        installed.then_some(package)
    };
    let mut found: Vec<Package> = listed.lines().filter_map(package).collect();
    found.sort_by(|one, two| one.name.cmp(&two.name));
    found
}

pub fn packages() -> Result<Vec<Package>, String> {
    let format = "${db:Status-Abbrev}\t${Package}\t${Version}\t${binary:Summary}\n";
    Ok(packages_in(&asked(&["-W", "-f", format, OURS])?))
}

pub fn needed(listed: &str) -> BTreeSet<String> {
    let each = listed.split([',', '|', '\n']);
    let names = each.map(|each| each.split(['(', ':', '[']).next().unwrap_or(each).trim());
    let others = names
        .filter(|name| !name.is_empty() && !name.starts_with(START) && !name.starts_with(LIBRARY));
    others.map(str::to_string).collect()
}

pub fn built_on() -> Result<Vec<String>, String> {
    let needed = needed(&asked(&["-W", "-f", "${Depends}, ${Recommends}\n", OURS])?);
    let listed = asked(&["-W", "-f", "${db:Status-Abbrev}\t${Package}\n"])?;
    let installed: BTreeSet<&str> = listed
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(status, _)| status.starts_with("ii"))
        .map(|(_, name)| name)
        .collect();
    let here = needed.into_iter();
    Ok(here
        .filter(|name| installed.contains(name.as_str()))
        .collect())
}

fn folder(package: &str) -> PathBuf {
    Path::new(DOCS).join(package)
}

fn shipped(package: &str, files: &[&str]) -> Option<PathBuf> {
    let plain = !package.is_empty() && !package.contains('/') && !package.starts_with('.');
    let mut files = files.iter().map(|file| folder(package).join(file));
    files.find(|file| plain && file.is_file())
}

pub fn copyright(package: &str) -> Option<PathBuf> {
    shipped(package, &[COPYRIGHT])
}

pub fn credits(package: &str) -> Option<PathBuf> {
    shipped(package, &CREDITS)
}

fn read(package: &str) -> String {
    let path = copyright(package);
    let text = path.and_then(|path| fs::read_text(&path, MOST).ok());
    text.unwrap_or_default()
}

pub fn license_in(text: &str) -> String {
    let mut whole = false;
    let mut first = None;
    let mut field = "";
    for line in text.lines() {
        let value = match line.split_once(':') {
            Some((name, value)) if !line.starts_with([' ', '\t']) => {
                field = name;
                value.trim()
            }
            _ => line.trim(),
        };
        match field {
            "Files" if value == "*" => whole = true,
            "License" if !value.is_empty() && line.starts_with("License") => {
                if whole {
                    return value.to_string();
                }
                first.get_or_insert(value);
            }
            _ => {}
        }
        if line.trim().is_empty() {
            field = "";
        }
    }
    match first {
        Some(first) => first.to_string(),
        None if text.trim_start().starts_with(GPL) && text.contains("Version 3") => {
            "GPL-3.0".to_string()
        }
        None => String::new(),
    }
}

pub fn license(package: &str) -> String {
    license_in(&read(package))
}

fn kind(text: &str) -> &'static str {
    let first = |words: &str| text.find(words);
    let known = [
        (first("SIL OPEN FONT LICENSE"), "OFL-1.1"),
        (first("Permission is hereby granted, free of charge"), "MIT"),
        (first("Apache License"), "Apache-2.0"),
        (first("Redistribution and use in source and binary"), "BSD"),
    ];
    let found = known.into_iter().filter_map(|(at, name)| Some((at?, name)));
    found.min().map_or("", |(_, name)| name)
}

fn holder(line: &str) -> Option<String> {
    let rest = line.strip_prefix("Copyright ")?;
    let rest = rest.trim_start_matches("(c)").trim_start_matches("(C)");
    let rest = rest.trim_start_matches('©').trim();
    let dated = |letter: char| letter.is_ascii_digit() || " ,-–".contains(letter);
    let name = rest.trim_start_matches(dated).trim_end_matches('.');
    let marked = line.starts_with("Copyright (") || rest.starts_with(|c: char| c.is_ascii_digit());
    (marked && !name.is_empty() && line.len() <= LONGEST).then(|| name.to_string())
}

pub fn works_in(text: &str) -> Vec<Work> {
    let Some(at) = text.find(END) else {
        return Vec::new();
    };
    let rest = &text[at..];
    let rest = rest.split_once('\n').map_or("", |(_, rest)| rest);
    let mut found: Vec<Work> = Vec::new();
    let mut what = "";
    let mut from = 0;
    for line in rest.split_inclusive('\n') {
        let words = line.trim();
        if let Some(holder) = holder(words) {
            let license = kind(&rest[from..]).to_string();
            let work = Work {
                holder,
                what: what.trim_end_matches([':', '.']).to_string(),
                license,
            };
            if !found.contains(&work) {
                found.push(work);
            }
        } else if words.ends_with([':', '.'])
            && words.to_lowercase().contains("licen")
            && words.len() <= 400
        {
            what = words;
        }
        from += line.len();
    }
    found
}

pub fn works() -> Result<BTreeMap<String, Vec<Work>>, String> {
    let packages = packages()?;
    let each = packages.into_iter().map(|package| {
        let works = works_in(&read(&package.name));
        (package.name, works)
    });
    Ok(each.filter(|(_, works)| !works.is_empty()).collect())
}
