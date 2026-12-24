use solanum_common::run::Limit;

pub const ENGLISH: &str = "us";
const KEYMAPS: &str = "ckbcomp";
const PATIENCE: u64 = 10;
const LONGEST: usize = 16 << 20;
const MOST: usize = 4;
const BY_HAND: usize = 2;
const OTHER_LETTERS: [&str; 38] = [
    "af", "am", "ara", "bd", "bg", "brai", "bt", "by", "eg", "et", "ge", "gn", "gr", "il", "in",
    "iq", "ir", "kg", "kh", "kz", "la", "lk", "ma", "mk", "mm", "mn", "mv", "my", "np", "pk", "rs",
    "ru", "sy", "th", "tj", "tz", "ua", "uz",
];

pub type Pair = (String, String);
pub type Types<'a> = &'a dyn Fn(&str, &str) -> bool;

fn letters(keymap: &str) -> usize {
    let symbols = |line: &str| {
        let (held, key) = line.split_once("keycode")?;
        let (_, symbols) = key.split_once('=')?;
        let many = match held.trim() {
            "" => BY_HAND,
            "plain" | "shift" => 1,
            _ => 0,
        };
        let symbols = symbols.split_whitespace().take(many);
        let plain = symbols.map(|symbol| symbol.trim_start_matches('+').to_lowercase());
        Some(plain.collect::<Vec<_>>())
    };
    let typed: Vec<String> = keymap.lines().filter_map(symbols).flatten().collect();
    let there = |letter: &char| typed.contains(&format!("u+{:04x}", u32::from(*letter)));
    ('a'..='z').filter(there).count()
}

pub fn types_in(keymap: &str) -> bool {
    letters(keymap) > ('a'..='z').count() / 2 || !keymap.contains("keycode")
}

pub fn types(layout: &str, variant: &str) -> bool {
    if OTHER_LETTERS.contains(&layout) {
        return false;
    }
    let args = ["-layout", layout, "-variant", variant];
    let made = Limit::secs(PATIENCE).most(LONGEST).capture(KEYMAPS, &args);
    made.map_or(true, |made| !made.ok() || types_in(&made.text()))
}

pub fn paired(layouts: &str, variants: &str) -> Vec<Pair> {
    let mut variants = variants.split(',').map(str::to_string);
    let pair = |layout: &str| (layout.to_string(), variants.next().unwrap_or_default());
    layouts.split(',').map(pair).collect()
}

pub fn joined(pairs: &[Pair]) -> (String, String) {
    let part = |of: fn(&Pair) -> &str| pairs.iter().map(of).collect::<Vec<_>>().join(",");
    (part(|pair| &pair.0), part(|pair| &pair.1))
}

fn english(pairs: &[Pair], types: Types) -> Option<usize> {
    let own = |(layout, variant): &Pair| layout == ENGLISH && types(layout, variant);
    pairs.iter().position(own)
}

pub fn first(picked: &[Pair], types: Types) -> Vec<Pair> {
    let mut pairs = picked.to_vec();
    let led = pairs.first();
    if led.is_none_or(|(layout, variant)| types(layout, variant)) {
        return pairs;
    }
    let english = match english(&pairs, types) {
        Some(at) => pairs.remove(at),
        None => (ENGLISH.to_string(), String::new()),
    };
    pairs.insert(0, english);
    pairs.truncate(MOST);
    pairs
}

fn guessed(pairs: &[Pair]) -> Vec<Pair> {
    let brought = match pairs {
        [(first, variant), (second, _), ..] => {
            first == ENGLISH && variant.is_empty() && OTHER_LETTERS.contains(&second.as_str())
        }
        _ => false,
    };
    pairs[usize::from(brought)..].to_vec()
}

fn read(kept: &str) -> Vec<Pair> {
    let pair = |each: &str| match each.trim_end_matches(')').split_once('(') {
        Some((layout, variant)) => (layout.to_string(), variant.to_string()),
        None => (each.to_string(), String::new()),
    };
    kept.split(',').map(pair).collect()
}

pub fn picked(pairs: &[Pair], kept: &str) -> Vec<Pair> {
    let named = read(kept);
    let (english, others) = pairs.split_at(pairs.len().min(1));
    let mut rest = named.clone();
    if let Some(at) = named.iter().position(|pair| english.contains(pair)) {
        rest.remove(at);
    }
    let led = english.iter().all(|(layout, _)| layout == ENGLISH);
    match named == pairs || (led && rest == others) {
        true => named,
        false => guessed(pairs),
    }
}

pub fn kept(picked: &[Pair], pairs: &[Pair]) -> String {
    let pair = |(layout, variant): &Pair| match variant.as_str() {
        "" => layout.clone(),
        variant => format!("{layout}({variant})"),
    };
    let fits = picked.len() < MOST || pairs.contains(&picked[MOST - 1]);
    match fits && guessed(pairs) != picked {
        true => picked.iter().map(pair).collect::<Vec<_>>().join(","),
        false => String::new(),
    }
}
