use crate::here::on_path;
use crate::night;
use crate::own::Own;
use crate::values::{NO, YES};

pub const ROWS: &[Own] = &[
    Own {
        name: "display.night",
        here: lit,
        get: || Ok(if night::on() { YES } else { NO }.to_string()),
        set: |on| night::switch(on == YES),
        choices: None,
    },
    Own {
        name: "display.night-from",
        here: lit,
        get: || night::hour(night::FROM),
        set: |hour| night::set_hour(night::FROM, hour),
        choices: None,
    },
    Own {
        name: "display.night-to",
        here: lit,
        get: || night::hour(night::TO),
        set: |hour| night::set_hour(night::TO, hour),
        choices: None,
    },
];

fn lit() -> bool {
    on_path(night::PROGRAM)
}
