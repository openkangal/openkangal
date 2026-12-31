// SPDX-License-Identifier: AGPL-3.0-or-later
//! Making friends with another computer beside the window: it can take many
//! seconds, or for ever when nobody answers. The window asks how far it is
//! and may stop it; one that was stopped makes no friend, however late the
//! answer comes.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::code::Code;
use crate::there::pair_with;
use crate::{Home, RemoteError};

/// What it waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The computer at the address, and its key.
    Finds,
    /// That it says who it is.
    Greets,
    /// That it takes the code.
    Says,
}

enum State {
    Goes(Step),
    Stopped,
    /// The name of the new friend; `None`: it was taken.
    Over(Option<Result<String, RemoteError>>),
}

/// Shared by the window and the thread that makes the friend.
pub(crate) struct Way(Mutex<State>);

impl Way {
    pub fn new() -> Way {
        Way(Mutex::new(State::Goes(Step::Finds)))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next step; not when it was stopped.
    pub fn goes_to(&self, step: Step) -> Result<(), RemoteError> {
        match &mut *self.state() {
            State::Goes(own) => {
                *own = step;
                Ok(())
            }
            _ => Err(RemoteError::Stopped),
        }
    }

    /// The last step `f`, which nobody can stop any more: either it is
    /// stopped before and nothing is done, or all of it is done.
    pub fn ends_with<T>(
        &self,
        f: impl FnOnce() -> Result<T, RemoteError>,
    ) -> Result<T, RemoteError> {
        let state = self.state();
        match *state {
            State::Goes(_) => f(),
            _ => Err(RemoteError::Stopped),
        }
    }

    fn is_over(&self, outcome: Result<String, RemoteError>) {
        let mut state = self.state();
        if matches!(*state, State::Goes(_)) {
            *state = State::Over(Some(outcome));
        }
    }
}

/// One that goes on. Dropping it stops it.
pub struct Pairing(Arc<Way>);

impl Pairing {
    /// Asks the computer at `address`, which shows `code`, to compute for us;
    /// `name` is how it will know us.
    pub fn begin(home: &Home, name: &str, address: &str, code: Code) -> Pairing {
        let way = Arc::new(Way::new());
        let (own, home) = (way.clone(), home.clone());
        let (name, address) = (name.to_owned(), address.to_owned());
        let thread = std::thread::Builder::new().name("make a friend".into());
        let begun = thread.spawn(move || {
            let outcome = pair_with(&home, &name, &address, &code, &own);
            own.is_over(outcome);
        });
        if let Err(why) = begun {
            way.is_over(Err(RemoteError::Files(why.to_string())));
        }
        Pairing(way)
    }

    /// What it waits for; `None`: it is over or was stopped.
    pub fn step(&self) -> Option<Step> {
        match *self.0.state() {
            State::Goes(step) => Some(step),
            _ => None,
        }
    }

    /// What came of it, once: how the friend is called from now on.
    pub fn take(&self) -> Option<Result<String, RemoteError>> {
        match &mut *self.0.state() {
            State::Over(outcome) => outcome.take(),
            _ => None,
        }
    }

    /// Returns at once. The thread ends when the other side answers or its
    /// time is up, and changes nothing any more.
    pub fn stop(&self) {
        let mut state = self.0.state();
        if matches!(*state, State::Goes(_)) {
            *state = State::Stopped;
        }
    }
}

impl Drop for Pairing {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_stopped_does_nothing_any_more() {
        let way = Arc::new(Way::new());
        let pairing = Pairing(way.clone());
        way.goes_to(Step::Says).unwrap();
        assert_eq!(pairing.step(), Some(Step::Says));
        pairing.stop();
        assert_eq!(way.goes_to(Step::Says), Err(RemoteError::Stopped));
        let done: Result<(), _> = way.ends_with(|| panic!("it was stopped"));
        assert_eq!(done, Err(RemoteError::Stopped));
        way.is_over(Ok("Tower".into()));
        assert!(pairing.step().is_none() && pairing.take().is_none());
    }

    #[test]
    fn what_came_of_it_is_told_once() {
        let way = Arc::new(Way::new());
        let pairing = Pairing(way.clone());
        assert_eq!(way.ends_with(|| Ok(3)), Ok(3));
        way.is_over(Ok("Tower".into()));
        pairing.stop();
        assert_eq!(pairing.take(), Some(Ok("Tower".into())));
        assert_eq!(pairing.take(), None);
    }
}
