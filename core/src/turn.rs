use std::thread;
use std::time::{Duration, Instant};

use solanum_common::lock::{self, Busy, Held};
use solanum_common::words::t;

const LONGEST: Duration = Duration::from_secs(20);
const TICK: Duration = Duration::from_millis(200);

pub fn mine() -> Result<Held, String> {
    let end = Instant::now() + LONGEST;
    loop {
        match lock::changing("settings") {
            Ok(held) => return Ok(held),
            Err(Busy::Held(_)) if Instant::now() < end => thread::sleep(TICK),
            Err(Busy::Held(_)) => {
                let words = "An update or something like it is changing this computer. Try again once it's done";
                return Err(t(words, &[]));
            }
            Err(busy) => return Err(busy.to_string()),
        }
    }
}
