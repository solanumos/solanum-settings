use solanum_common::words::t;

use crate::check::one_line;
use crate::row::{Choice, Keep, Kind, Row};
use crate::{clock, own, root};

pub const YES: &str = "yes";
pub const NO: &str = "no";

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn number(value: &str) -> Option<f64> {
    let unsigned = value.strip_prefix('-').unwrap_or(value);
    let (whole, part) = unsigned.split_once('.').unwrap_or((unsigned, "0"));
    (digits(whole) && digits(part)).then(|| value.parse().ok())?
}

impl Row {
    pub(crate) fn choices_fit(&self) -> Result<(), String> {
        let mut seen: Vec<&str> = Vec::new();
        for choice in &self.choices {
            let plain = one_line(&choice.value) && choice.value.trim() == choice.value;
            let labelled = self.kind == Kind::Toggle || one_line(&choice.label);
            if !plain || !labelled || seen.contains(&choice.value.as_str()) {
                return Err("each choice needs a plain value and a label, once".to_string());
            }
            seen.push(&choice.value);
        }
        let live = matches!(self.keep(), Keep::Own(own) if own.choices.is_some());
        let fine = match self.kind {
            Kind::Toggle => seen.iter().all(|value| [YES, NO].contains(value)),
            Kind::Choice if live => seen.is_empty(),
            Kind::Choice => seen.len() >= 2,
            Kind::Arrange => live || !seen.is_empty(),
            _ => seen.is_empty(),
        };
        if fine {
            Ok(())
        } else {
            Err("a toggle's values are yes and no; a choice has two or more".to_string())
        }
    }

    pub(crate) fn slider_fits(&self) -> Result<(), String> {
        match (self.kind, self.min, self.max, self.step) {
            (Kind::Slider, Some(min), Some(max), Some(step)) if min < max && step > 0.0 => Ok(()),
            (Kind::Slider, ..) => {
                Err("a slider needs a min below its max and a step above 0".to_string())
            }
            (_, None, None, None) => Ok(()),
            _ => Err("only a slider has a min, a max and a step".to_string()),
        }
    }

    pub fn settle(&mut self) {
        if self.kind != Kind::Toggle {
            return;
        }
        for (value, label) in [(YES, "On"), (NO, "Off")] {
            if !self.choices.iter().any(|choice| choice.value == value) {
                self.choices.push(Choice {
                    value: value.to_string(),
                    ..Choice::default()
                });
            }
            for choice in &mut self.choices {
                if choice.value == value && choice.label.is_empty() {
                    choice.label = label.to_string();
                }
            }
        }
        self.choices.sort_by_key(|choice| choice.value != YES);
    }

    fn on_a_step(&self, value: &str) -> bool {
        let (Some(min), Some(max), Some(step)) = (self.min, self.max, self.step) else {
            return false;
        };
        let Some(number) = number(value) else {
            return false;
        };
        let steps = (number - min) / step;
        number >= min - 1e-9 && number <= max + 1e-9 && (steps - steps.round()).abs() < 1e-6
    }

    pub fn options(&self) -> Vec<Choice> {
        let live = match self.keep() {
            Keep::Own(own) => own.choices,
            _ => None,
        };
        let Some(live) = live else {
            return self.choices.clone();
        };
        let made = |(value, label): (String, String)| Choice {
            value,
            label,
            ..Choice::default()
        };
        live().into_iter().map(made).collect()
    }

    fn arranged(&self, value: &str) -> bool {
        let options = self.options();
        let known = |name: &str| options.iter().any(|choice| choice.value == name);
        let mut names = value.split(['|', ' ']).filter(|name| !name.is_empty());
        let lines = value.split('|').count();
        lines == self.lines.len().max(1) && names.all(known)
    }

    pub fn allows(&self, value: &str) -> Result<(), String> {
        let name = &self.name;
        let listed = || self.options().iter().any(|choice| choice.value == value);
        let fine = match self.kind {
            Kind::Toggle | Kind::Choice => listed(),
            Kind::Arrange => self.arranged(value),
            Kind::Slider => self.on_a_step(value),
            Kind::Time => clock::minutes(value).is_some(),
            Kind::Text => !value.contains(['\n', '\r', '\0']) && value.trim() == value,
            Kind::Button | Kind::Note => false,
        };
        if let (true, Keep::Root(verb)) = (fine, self.keep()) {
            return root::allows(verb, value);
        }
        if fine {
            return Ok(());
        }
        let options = self.options();
        let values: Vec<&str> = options.iter().map(|choice| choice.value.as_str()).collect();
        let [min, max, step] = [self.min, self.max, self.step].map(Option::unwrap_or_default);
        Err(match self.kind {
            Kind::Toggle | Kind::Choice => t("%s takes one of: %s", &[name, &values.join(", ")]),
            Kind::Slider => t(
                "%s takes a number from %s to %s, in steps of %s",
                &[name, &min, &max, &step],
            ),
            Kind::Arrange => t(
                "%s takes %s lines with | between, each of: %s",
                &[name, &self.lines.len().max(1), &values.join(" ")],
            ),
            Kind::Time => t("This isn't a time, such as 21:30", &[]),
            Kind::Text if value.trim() == value => t("This isn't one line", &[]),
            Kind::Text => t("There's a space before or after it", &[]),
            Kind::Button | Kind::Note => t("%s has no value", &[name]),
        })
    }

    pub fn takes(&self, value: &str) -> Result<(), String> {
        self.allows(value)?;
        match self.keep() {
            Keep::Own(kept) => own::takes(kept.name, value),
            _ => Ok(()),
        }
    }

    pub fn stepped(&self, value: &str, by: f64) -> Option<String> {
        let (min, max, step) = (self.min?, self.max?, self.step?);
        let most = ((max - min) / step + 1e-6).floor();
        let now = (number(value)? - min) / step;
        let on = if by < 0.0 {
            (now - 1e-6).ceil()
        } else {
            (now + 1e-6).floor()
        };
        let steps = on + by;
        let next = min + steps.clamp(0.0, most) * step;
        let places = step.to_string();
        let places = places.split_once('.').map_or(0, |(_, part)| part.len());
        let next = format!("{next:.places$}").parse::<f64>().ok()?;
        Some((next + 0.0).to_string())
    }

    pub fn reading(&self, value: &str) -> String {
        match t(&self.unit, &[]).as_str() {
            "" => value.to_string(),
            "%" => format!("{value}%"),
            unit => format!("{value} {unit}"),
        }
    }

    pub fn shown(&self, value: &str) -> String {
        let label = self.choices.iter().find(|choice| choice.value == value);
        match self.kind {
            Kind::Toggle if value == YES => t("ON", &[]),
            Kind::Toggle => t("OFF", &[]),
            Kind::Choice => label
                .map(|choice| choice.label.clone())
                .or_else(|| own::told(&self.name, value).filter(|_| self.own))
                .unwrap_or_else(|| value.to_string()),
            Kind::Slider if !self.unit.is_empty() => format!("{value} {}", self.unit),
            _ => value.to_string(),
        }
    }
}
