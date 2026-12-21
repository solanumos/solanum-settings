use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

struct State<T> {
    turn: u64,
    found: Option<(Instant, T)>,
}

pub struct Fresh<T>(Mutex<State<T>>);

impl<T: Clone> Fresh<T> {
    pub const fn new() -> Fresh<T> {
        Fresh(Mutex::new(State {
            turn: 0,
            found: None,
        }))
    }

    fn state(&self) -> MutexGuard<'_, State<T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn kept(&self, within: Duration) -> Result<T, u64> {
        let state = self.state();
        let found = state.found.as_ref();
        let fresh = found.filter(|(at, _)| at.elapsed() < within);
        fresh.map(|(_, found)| found.clone()).ok_or(state.turn)
    }

    pub fn get(&self, within: Duration, find: impl FnOnce() -> T) -> T {
        let turn = match self.kept(within) {
            Ok(found) => return found,
            Err(turn) => turn,
        };
        let found = find();
        let mut state = self.state();
        if state.turn == turn {
            state.found = Some((Instant::now(), found.clone()));
        }
        found
    }

    pub fn forget(&self) {
        let mut state = self.state();
        state.turn += 1;
        state.found = None;
    }
}

impl<T: Clone> Default for Fresh<T> {
    fn default() -> Fresh<T> {
        Fresh::new()
    }
}
