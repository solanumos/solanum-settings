use std::time::Duration;

use crate::moment::Gap;

pub const REST: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Breaks {
    every: Duration,
    used: Duration,
    away: Duration,
}

impl Breaks {
    pub fn every(minutes: u64) -> Breaks {
        Breaks {
            every: Duration::from_secs(minutes * 60),
            ..Breaks::default()
        }
    }

    pub fn gone_for(&mut self, time: Duration) {
        self.away += time;
    }

    pub fn due(&mut self, gap: &Gap, there: bool) -> bool {
        self.away += gap.asleep;
        if !there {
            self.away += gap.awake;
        }
        if self.away >= REST {
            self.used = Duration::ZERO;
        }
        if !there {
            return false;
        }
        self.away = Duration::ZERO;
        self.used += gap.awake;
        let due = !self.every.is_zero() && self.used >= self.every;
        if due {
            self.used = Duration::ZERO;
        }
        due
    }
}
