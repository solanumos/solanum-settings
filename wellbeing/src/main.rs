use std::process::ExitCode;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use settings_core::{clock, screen_time};
use solanum_common::log;
use solanum_common::run::Limit;
use solanum_common::sway::{Event, EventType, Sway};
use solanum_common::words::{self, t};

mod idle;
mod plan;
mod tell;
mod watch;

use plan::Plan;
use watch::Watch;

const NAME: &str = "solanum-wellbeing";
const USAGE: &str = "usage: solanum-wellbeing run | day [YYYY-MM-DD] | forget";
const UNIT: &str = "solanum-wellbeing.service";
const TICK: i64 = 30;
const PATIENCE: u64 = 30;
const FAILED: u8 = 1;
const REFUSED: u8 = 2;

pub enum Heard {
    Sway(Box<Event>),
    Gone,
    Away,
    Back,
    Silent,
    Stop,
}

fn heed_stop(tell: Sender<Heard>) -> Result<(), String> {
    let mut stops: libc::sigset_t = unsafe { std::mem::zeroed() };
    unsafe {
        libc::sigemptyset(&mut stops);
        libc::sigaddset(&mut stops, libc::SIGTERM);
        libc::pthread_sigmask(libc::SIG_BLOCK, &stops, std::ptr::null_mut());
    }
    let wait = move || {
        let mut which = 0;
        unsafe { libc::sigwait(&stops, &mut which) };
        let _ = tell.send(Heard::Stop);
    };
    thread::Builder::new()
        .name("stop".to_string())
        .spawn(wait)
        .map(drop)
        .map_err(|error| t("A stop can't be waited for: %s", &[&error]))
}

fn listen(sway: &Sway, tell: Sender<Heard>) -> Result<(), String> {
    let kinds = [EventType::Window, EventType::Workspace];
    let events = sway
        .events(&kinds)
        .map_err(|error| t("Sway can't be reached: %s", &[&error]))?;
    let pass = move || {
        for event in events {
            if tell.send(Heard::Sway(Box::new(event))).is_err() {
                return;
            }
        }
        let _ = tell.send(Heard::Gone);
    };
    thread::Builder::new()
        .name("sway".to_string())
        .spawn(pass)
        .map(drop)
        .map_err(|error| t("Sway can't be followed: %s", &[&error]))
}

fn next() -> Instant {
    let left = TICK - clock::now().rem_euclid(TICK);
    Instant::now() + Duration::from_secs(left.unsigned_abs())
}

fn follow() -> Result<(), String> {
    if let Err(error) = plan::runs() {
        log::warn(format_args!("reload.d can't tell what runs: {error}"));
    }
    let plan = Plan::load();
    if plan.idle() {
        return Ok(());
    }
    let sway = Sway::connect().map_err(|error| t("Sway can't be reached: %s", &[&error]))?;
    let (tell, heard) = mpsc::channel();
    heed_stop(tell.clone())?;
    listen(&sway, tell.clone())?;
    let _idle = idle::follow(tell)?;
    let mut watch = Watch::new(plan, sway);
    let mut due = next();
    loop {
        if Instant::now() >= due {
            watch.tick();
            due = next();
        }
        match heard.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(Heard::Sway(event)) => watch.saw(&event),
            Ok(Heard::Away) => watch.left(),
            Ok(Heard::Back) => watch.came(),
            Ok(Heard::Gone | Heard::Stop) => {
                watch.end();
                return Ok(());
            }
            Ok(Heard::Silent) | Err(RecvTimeoutError::Disconnected) => {
                watch.end();
                return Err(t("swayidle stopped, so who's there can't be told", &[]));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn day(date: &str) -> Result<(), String> {
    if screen_time::noon(date).is_none() {
        return Err(t("%s isn't a day such as 2026-12-21", &[&date]));
    }
    let day = screen_time::read(&screen_time::folder(), date);
    println!("{}\t{date}", screen_time::long(day.total()));
    for (app, seconds) in day.most_used() {
        println!("{}\t{app}", screen_time::long(seconds));
    }
    Ok(())
}

fn systemctl(verb: &str) -> Result<(), String> {
    let output = Limit::secs(PATIENCE)
        .capture("systemctl", &["--user", verb, UNIT])
        .map_err(|error| t("%s didn't run: %s", &[&"systemctl", &error]))?;
    match output.ok() {
        true => Ok(()),
        false => Err(t("%s failed: %s", &[&"systemctl", &output.errors()])),
    }
}

fn forget() -> Result<(), String> {
    systemctl("stop")?;
    let gone = screen_time::forget().and_then(|()| tell::again(watch::LIMIT));
    gone.and(systemctl("start"))
}

fn main() -> ExitCode {
    log::start(NAME);
    words::start("settings");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args.as_slice() {
        ["run"] => follow(),
        ["day"] => day(&screen_time::date(clock::now())),
        ["day", date] => day(date),
        ["forget"] => forget(),
        _ => {
            eprintln!("{NAME}: {USAGE}");
            return ExitCode::from(REFUSED);
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{NAME}: {why}");
            ExitCode::from(FAILED)
        }
    }
}
