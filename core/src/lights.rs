use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::here::on_path;
use crate::outside;

const PROGRAM: &str = "brightnessctl";
const PATIENCE: u64 = 3;
const LEVELS: u64 = 4;
const QUARTERS: [u64; 5] = [0, 25, 50, 75, 100];

#[derive(Clone, Copy)]
pub enum Light {
    Screen,
    Keyboard,
}

impl Light {
    fn device(self) -> &'static [&'static str] {
        match self {
            Light::Screen => &["-c", "backlight"],
            Light::Keyboard => &["-c", "leds", "-d", "*::kbd_backlight"],
        }
    }

    fn read(self) -> Result<(u64, u64), String> {
        let mut args = vec!["-m"];
        args.extend(self.device());
        let output = Limit::secs(PATIENCE)
            .capture(PROGRAM, &args)
            .map_err(|error| t("%s didn't run: %s", &[&PROGRAM, &error]))?;
        let text = output.text();
        let fields: Vec<&str> = text.lines().next().unwrap_or_default().split(',').collect();
        let found = match fields.as_slice() {
            [_, _, now, _, most] if output.ok() => now.parse().ok().zip(most.parse().ok()),
            _ => None,
        };
        found
            .filter(|(_, most)| *most > 0)
            .ok_or_else(|| t("There's no light to change here", &[]))
    }

    pub fn here(self) -> bool {
        on_path(PROGRAM) && self.read().is_ok()
    }

    pub fn percent(self) -> Result<u64, String> {
        self.read().map(|(now, most)| (now * 100 + most / 2) / most)
    }

    pub fn set(self, percent: u64) -> Result<(), String> {
        let (_, most) = self.read()?;
        let level = ((percent * most + 50) / 100).to_string();
        let mut args = vec!["-q"];
        args.extend(self.device());
        args.extend(["set", level.as_str()]);
        outside::run(PROGRAM, &args).map(drop)
    }

    pub fn steps(self) -> Vec<(String, String)> {
        let (now, most) = match (self.percent(), self.read()) {
            (Ok(now), Ok((_, most))) => (now, most),
            _ => return Vec::new(),
        };
        let mut steps: Vec<u64> = match most {
            0..=LEVELS => (0..=most)
                .map(|level| (level * 100 + most / 2) / most)
                .collect(),
            _ => QUARTERS.to_vec(),
        };
        if !steps.contains(&now) {
            steps.push(now);
            steps.sort_unstable();
        }
        let label = |step: u64| match step {
            0 => t("Off", &[]),
            100 => t("Full", &[]),
            step => format!("{step}%"),
        };
        steps
            .into_iter()
            .map(|step| (step.to_string(), label(step)))
            .collect()
    }
}
