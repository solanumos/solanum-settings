use std::time::Duration;

use settings_core::clock;

const SAME: u64 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    pub wall: i64,
    pub awake: Duration,
    pub running: Duration,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gap {
    pub awake: Duration,
    pub asleep: Duration,
    pub steady: bool,
}

fn read(which: libc::clockid_t) -> Duration {
    let mut time: libc::timespec = unsafe { std::mem::zeroed() };
    if unsafe { libc::clock_gettime(which, &mut time) } != 0 {
        return Duration::ZERO;
    }
    let seconds = u64::try_from(time.tv_sec).unwrap_or(0);
    Duration::new(seconds, u32::try_from(time.tv_nsec).unwrap_or(0))
}

impl Moment {
    pub fn now() -> Moment {
        Moment {
            wall: clock::now(),
            awake: read(libc::CLOCK_MONOTONIC),
            running: read(libc::CLOCK_BOOTTIME),
        }
    }

    pub fn since(&self, before: &Moment) -> Gap {
        let awake = self.awake.saturating_sub(before.awake);
        let running = self.running.saturating_sub(before.running);
        let passed = i64::try_from(running.as_secs()).unwrap_or(i64::MAX);
        let shown = self.wall.saturating_sub(before.wall);
        Gap {
            awake,
            asleep: running.saturating_sub(awake),
            steady: shown.abs_diff(passed) <= SAME,
        }
    }
}
