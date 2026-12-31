// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stopping a long kernel operation from outside
//! (docs/design/large-documents.md, "Stopping inside a pair").
//!
//! The caller installs a check on the thread that runs the operation
//! ([`install`]); the long loops of the kernel (the subdivision and the
//! marching of intersections, the face pairs of a boolean, the distance
//! between faces) ask it now and then ([`stopped`]) and return early once it
//! says so. What an operation returns after that means nothing: the caller
//! asks [`stopped`] and throws it away. Nothing is cached meanwhile. The
//! check may read a cancel flag or a clock; the kernel knows neither.
//! Without a check installed nothing ever stops. Work spread over threads
//! ([`crate::parallel`]) carries the check along.
//!
//! Two ways to stop. With [`install`] the operation returns early and the
//! caller looks. With [`run`] it does not return at all: the first loop that
//! learns of the stop unwinds the stack up to [`run`], which says
//! [`Stopped`]. Nothing between them (a dialog, the update of a feature)
//! ever sees, stores or reports a result cut short, so this is the way for
//! callers that are many layers above the kernel. A panic of any other kind
//! goes through.

use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::Arc;

/// Says whether the operation should stop. Once true it must stay true.
pub type Check = Arc<dyn Fn() -> bool + Send + Sync>;

thread_local! {
    static CHECK: RefCell<Option<Check>> = const { RefCell::new(None) };
    /// The check said so once on this thread since it was installed.
    static STOPPED: Cell<bool> = const { Cell::new(false) };
    static ASKED: Cell<u32> = const { Cell::new(0) };
    /// A stop unwinds the stack ([`run`]) instead of being returned.
    static UNWINDS: Cell<bool> = const { Cell::new(false) };
}

/// The operation was stopped: there is no result ([`run`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped;

/// Puts the check that was there before back when dropped (see
/// [`install`]).
pub struct Installed {
    before: Option<Check>,
    stopped: bool,
    unwinds: bool,
}

impl Drop for Installed {
    fn drop(&mut self) {
        let before = self.before.take();
        CHECK.with(|c| *c.borrow_mut() = before);
        STOPPED.with(|s| s.set(self.stopped));
        UNWINDS.with(|u| u.set(self.unwinds));
    }
}

/// Installs `check` on this thread until the guard is dropped. `None`: the
/// operations of this thread cannot be stopped.
#[must_use]
pub fn install(check: Option<Check>) -> Installed {
    install_as(check, false)
}

fn install_as(check: Option<Check>, unwinds: bool) -> Installed {
    Installed {
        before: CHECK.with(|c| c.replace(check)),
        stopped: STOPPED.with(|s| s.replace(false)),
        unwinds: UNWINDS.with(|u| u.replace(unwinds)),
    }
}

/// Runs `f` until it ends or `check` says stop; `None`: until it ends. After
/// a stop what `f` was changing is left as it was at that moment: hand it
/// only what is thrown away or put back then.
pub fn run<T>(check: Option<Check>, f: impl FnOnce() -> T) -> Result<T, Stopped> {
    let Some(check) = check else { return Ok(f()) };
    let _installed = install_as(Some(check), true);
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(made) => Ok(made),
        Err(payload) if payload.is::<Stopped>() => Err(Stopped),
        Err(payload) => resume_unwind(payload),
    }
}

/// The check installed on this thread. A limit of its own inside a longer
/// operation takes the place of the check of that one ([`run`]): it has to ask
/// this too, or the whole cannot be stopped meanwhile.
pub fn installed() -> Option<Check> {
    CHECK.with(|c| c.borrow().clone())
}

/// How the operations of a thread are stopped, to install it on another.
#[derive(Clone)]
pub(crate) struct Carried {
    check: Option<Check>,
    unwinds: bool,
}

/// How the operations of this thread are stopped.
pub(crate) fn carried() -> Carried {
    Carried {
        check: CHECK.with(|c| c.borrow().clone()),
        unwinds: UNWINDS.with(Cell::get),
    }
}

impl Carried {
    #[must_use]
    pub fn install(&self) -> Installed {
        install_as(self.check.clone(), self.unwinds)
    }
}

/// Whether the running operation should stop now. Does not return then
/// under [`run`].
pub fn stopped() -> bool {
    let stop = STOPPED.with(Cell::get) || CHECK.with(|c| c.borrow().as_ref().is_some_and(|f| f()));
    if stop {
        STOPPED.with(|s| s.set(true));
        leave();
    }
    stop
}

/// Under [`run`], unwinds to it. Without a message: this is no fault.
fn leave() {
    if UNWINDS.with(Cell::get) && !std::thread::panicking() {
        resume_unwind(Box::new(Stopped));
    }
}

/// A place in a long loop that has no way to say it was cut short: stops
/// there under [`run`], goes on otherwise.
pub(crate) fn stop_here() {
    if UNWINDS.with(Cell::get) {
        stopped();
    }
}

/// [`stopped`] for the inside of tight loops: asks the check only every
/// 64th time.
pub fn poll() -> bool {
    let n = ASKED.with(|a| {
        let n = a.get().wrapping_add(1);
        a.set(n);
        n
    });
    if n % 64 == 0 {
        stopped()
    } else {
        // Under `run` a stop was already noticed by unwinding.
        STOPPED.with(Cell::get)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn a_check_stops_its_thread_until_the_guard_is_gone() {
        assert!(!stopped());
        let flag = Arc::new(AtomicBool::new(false));
        let f = flag.clone();
        {
            let _g = install(Some(Arc::new(move || f.load(Ordering::SeqCst))));
            assert!(!stopped());
            flag.store(true, Ordering::SeqCst);
            assert!(stopped());
            assert!(poll(), "known to be stopped: said at once");
            let on_workers = crate::parallel::map(40, |_| stopped());
            assert!(on_workers.into_iter().all(|s| s));
            {
                let _inner = install(None);
                assert!(!stopped());
            }
            assert!(stopped());
        }
        assert!(!stopped());
    }

    #[test]
    fn run_leaves_the_operation_where_the_stop_is_noticed() {
        let flag = Arc::new(AtomicBool::new(false));
        let f = flag.clone();
        let check: Check = Arc::new(move || f.load(Ordering::SeqCst));
        assert_eq!(run(Some(check.clone()), || 7), Ok(7));
        let mut after = false;
        let r = run(Some(check.clone()), || {
            flag.store(true, Ordering::SeqCst);
            // Also out of the threads of a map.
            crate::parallel::map(40, |_| stopped());
            after = true;
        });
        assert_eq!(r, Err(Stopped));
        assert!(!after);
        assert!(!stopped(), "nothing is left behind");
        // Inside, a caller that looks for itself is asked nothing.
        let r = run(Some(check), || {
            let _own = install(Some(Arc::new(|| true)));
            stopped()
        });
        assert_eq!(r, Ok(true));
        // Another panic is no stop.
        let r = catch_unwind(|| run(Some(Arc::new(|| true)), || panic!("a fault")));
        assert!(r.is_err());
    }
}
