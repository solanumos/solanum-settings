use std::os::fd::RawFd;
use std::sync::atomic::{AtomicI32, Ordering};

const NONE: RawFd = -1;
const ENDS: [libc::c_int; 3] = [libc::SIGTERM, libc::SIGHUP, libc::SIGINT];

static ONE: u64 = 1;
static ASKED: AtomicI32 = AtomicI32::new(0);
static BELL: AtomicI32 = AtomicI32::new(NONE);

extern "C" fn asked(signal: libc::c_int) {
    ASKED.store(signal, Ordering::SeqCst);
    let bell = BELL.load(Ordering::SeqCst);
    if bell == NONE {
        return;
    }
    unsafe {
        let errno = *libc::__errno_location();
        libc::write(bell, (&raw const ONE).cast(), size_of::<u64>());
        *libc::__errno_location() = errno;
    }
}

extern "C" fn heard(_signal: libc::c_int) {}

fn handle(signals: &[libc::c_int], handler: extern "C" fn(libc::c_int)) {
    for signal in signals {
        unsafe { libc::signal(*signal, handler as libc::sighandler_t) };
    }
}

pub fn listen() {
    handle(&ENDS, asked);
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
        libc::signal(libc::SIGTTIN, libc::SIG_DFL);
        libc::signal(libc::SIGTTOU, libc::SIG_DFL);
    }
}

pub fn others_turn() {
    handle(&[libc::SIGINT, libc::SIGQUIT], heard);
}

pub fn own_turn() {
    handle(&[libc::SIGINT], asked);
    unsafe { libc::signal(libc::SIGQUIT, libc::SIG_DFL) };
}

pub fn ring(bell: Option<RawFd>) {
    BELL.store(bell.unwrap_or(NONE), Ordering::SeqCst);
}

pub fn signalled() -> bool {
    ASKED.load(Ordering::SeqCst) != 0
}

pub fn pass_on() {
    let signal = ASKED.load(Ordering::SeqCst);
    if signal != 0 {
        unsafe {
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }
    }
}
