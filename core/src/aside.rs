use std::fs;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

type Hook = Box<dyn Fn(bool) + Send + Sync>;

const ASKER: &str = "pkexec";
const TICK: Duration = Duration::from_millis(50);
const TERMINAL: libc::c_int = libc::STDIN_FILENO;

static HOOK: OnceLock<Hook> = OnceLock::new();
static TURN: Mutex<()> = Mutex::new(());

pub struct Aside {
    hook: &'static Hook,
    _turn: MutexGuard<'static, ()>,
}

struct Process {
    group: libc::pid_t,
    state: char,
    name: String,
}

pub fn on(hook: impl Fn(bool) + Send + Sync + 'static) {
    let _ = HOOK.set(Box::new(hook));
}

pub fn here() -> bool {
    HOOK.get().is_some() && unsafe { libc::geteuid() } != 0
}

pub fn step() -> Option<Aside> {
    let hook = HOOK.get().filter(|_| here())?;
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    hook(true);
    Some(Aside { hook, _turn: turn })
}

impl Drop for Aside {
    fn drop(&mut self) {
        (self.hook)(false);
    }
}

fn read(place: &str) -> Option<Process> {
    let stat = fs::read_to_string(format!("/proc/{place}/stat")).ok()?;
    let (start, rest) = stat.rsplit_once(')')?;
    let (_, name) = start.split_once('(')?;
    let mut fields = rest.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let group = fields.nth(1)?.parse().ok()?;
    Some(Process {
        group,
        state,
        name: name.to_string(),
    })
}

fn asks(process: &Process) -> bool {
    process.name == ASKER && !matches!(process.state, 'Z' | 'X')
}

fn group_asks(group: libc::pid_t) -> bool {
    let entries = fs::read_dir("/proc").into_iter().flatten().flatten();
    let mut names = entries.filter_map(|entry| entry.file_name().into_string().ok());
    names.any(|name| {
        let number = name.bytes().all(|byte| byte.is_ascii_digit());
        let process = number.then(|| read(&name)).flatten();
        process.is_some_and(|process| process.group == group && asks(&process))
    })
}

impl Aside {
    pub fn until_asked(self, id: u32) {
        while read(&id.to_string()).is_some_and(|process| asks(&process)) {
            thread::sleep(TICK);
        }
    }
}

fn front(group: libc::pid_t) {
    unsafe {
        let before = libc::signal(libc::SIGTTOU, libc::SIG_IGN);
        libc::tcsetpgrp(TERMINAL, group);
        libc::signal(libc::SIGTTOU, before);
    }
}

pub fn lend(id: u32) {
    let Some(process) = HOOK.get().and_then(|_| read(&id.to_string())) else {
        return;
    };
    let stopped = matches!(process.state, 'T');
    if !stopped || !group_asks(process.group) {
        return;
    }
    let Some(_aside) = step() else {
        return;
    };
    front(process.group);
    unsafe { libc::kill(-process.group, libc::SIGCONT) };
    while group_asks(process.group) {
        thread::sleep(TICK);
    }
    front(unsafe { libc::getpgrp() });
}
