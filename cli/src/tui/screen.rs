use std::fs::OpenOptions;
use std::io::{self, IsTerminal, Stdout, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Once};
use std::time::Duration;
use std::{panic, thread};

use crossterm::event::{self, Event, KeyEvent, KeyEventKind};
use crossterm::terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{cursor, execute, style};
use ratatui::backend::CrosstermBackend;
use ratatui::{Frame, Terminal};
use solanum_common::tui;
use solanum_common::words::t;

use super::text::{clean, console};
use crate::stop;

const GONE: libc::c_short = libc::POLLHUP | libc::POLLERR | libc::POLLNVAL;
const LONGEST: u128 = 60_000;
const NONE: RawFd = -1;
static ONE: u64 = 1;
static STDERR: AtomicI32 = AtomicI32::new(NONE);
static HOOKED: Once = Once::new();

#[derive(Clone)]
pub struct Bell(Arc<OwnedFd>);

pub struct Screen {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    lent: Option<Option<libc::termios>>,
    bell: Bell,
    _kit: tui::Screen,
}

fn polled(fd: RawFd) -> libc::pollfd {
    libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    }
}

fn gone() -> bool {
    let mut terminal = polled(libc::STDIN_FILENO);
    unsafe { libc::poll(&mut terminal, 1, 0) };
    terminal.revents & GONE != 0
}

fn silence() {
    let null = OpenOptions::new().write(true).open("/dev/null");
    for fd in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
        if let Ok(null) = &null {
            unsafe { libc::dup2(null.as_raw_fd(), fd) };
        }
    }
}

fn quiet() {
    if !io::stderr().is_terminal() {
        return;
    }
    let Ok(null) = OpenOptions::new().write(true).open("/dev/null") else {
        return;
    };
    unsafe {
        let kept = libc::fcntl(libc::STDERR_FILENO, libc::F_DUPFD_CLOEXEC, 0);
        if kept != NONE {
            STDERR.store(kept, Ordering::SeqCst);
            libc::dup2(null.as_raw_fd(), libc::STDERR_FILENO);
        }
    }
    HOOKED.call_once(|| {
        let told = panic::take_hook();
        panic::set_hook(Box::new(move |why| {
            aloud();
            told(why);
        }));
    });
}

fn aloud() {
    let kept = STDERR.swap(NONE, Ordering::SeqCst);
    if kept != NONE {
        unsafe {
            libc::dup2(kept, libc::STDERR_FILENO);
            libc::close(kept);
        }
    }
}

fn wipe() {
    if console() {
        let _ = execute!(io::stdout(), Clear(ClearType::All), cursor::MoveTo(0, 0));
    }
}

fn echo() -> Option<libc::termios> {
    let mut kept = MaybeUninit::<libc::termios>::uninit();
    let read = unsafe { libc::tcgetattr(libc::STDIN_FILENO, kept.as_mut_ptr()) } == 0;
    read.then(|| unsafe { kept.assume_init() })
}

fn stop_others() {
    if let Some(mut now) = echo() {
        now.c_lflag |= libc::TOSTOP;
        unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &now) };
    }
}

impl Bell {
    pub fn new() -> io::Result<Bell> {
        let bell = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
        match bell {
            ..0 => Err(io::Error::last_os_error()),
            bell => Ok(Bell(Arc::new(unsafe { OwnedFd::from_raw_fd(bell) }))),
        }
    }

    fn fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }

    pub fn ring(&self) {
        unsafe { libc::write(self.fd(), (&raw const ONE).cast(), size_of::<u64>()) };
    }

    fn hush(&self) {
        let mut rung = 0u64;
        unsafe { libc::read(self.fd(), (&raw mut rung).cast(), size_of::<u64>()) };
    }
}

impl Screen {
    pub fn start(bell: Bell) -> io::Result<Screen> {
        let kit = tui::Screen::start()?;
        style::force_color_output(true);
        stop_others();
        stop::listen();
        stop::ring(Some(bell.fd()));
        quiet();
        Ok(Screen {
            terminal: Terminal::new(CrosstermBackend::new(io::stdout()))?,
            lent: None,
            bell,
            _kit: kit,
        })
    }

    pub fn draw(&mut self, paint: impl FnOnce(&mut Frame)) -> io::Result<()> {
        self.terminal.draw(|frame| {
            paint(frame);
            clean(frame.buffer_mut());
        })?;
        Ok(())
    }

    pub fn wait(&self, limit: Option<Duration>) -> bool {
        let mut both = [polled(libc::STDIN_FILENO), polled(self.bell.fd())];
        let millis = |limit: Duration| limit.as_micros().div_ceil(1000).min(LONGEST);
        let limit = limit.map_or(-1, |limit| millis(limit) as libc::c_int);
        unsafe { libc::poll(both.as_mut_ptr(), 2, limit) };
        self.bell.hush();
        both[0].revents & GONE == 0
    }

    pub fn key(&self) -> io::Result<Option<KeyEvent>> {
        while event::poll(Duration::ZERO)? {
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => return Ok(Some(key)),
                _ => {}
            }
        }
        Ok(None)
    }

    pub fn lend(&mut self) -> io::Result<()> {
        terminal::disable_raw_mode()?;
        wipe();
        execute!(io::stdout(), LeaveAlternateScreen, cursor::Show)?;
        let waiting = t("Waiting for an administrator's password", &[]);
        let _ = writeln!(io::stdout(), "\n{waiting}\n");
        stop::others_turn();
        self.lent = Some(echo());
        Ok(())
    }

    pub fn take_back(&mut self) -> io::Result<()> {
        let Some(kept) = self.lent.take() else {
            return Ok(());
        };
        stop::own_turn();
        if let Some(kept) = kept {
            unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &kept) };
        }
        unsafe { libc::tcflush(libc::STDIN_FILENO, libc::TCIFLUSH) };
        terminal::enable_raw_mode()?;
        stop_others();
        execute!(io::stdout(), EnterAlternateScreen, cursor::Hide)?;
        self.terminal.clear()
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        stop::ring(None);
        aloud();
        if gone() {
            return silence();
        }
        if self.lent.is_none() && !thread::panicking() {
            wipe();
        }
    }
}
