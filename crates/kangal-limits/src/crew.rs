// SPDX-License-Identifier: AGPL-3.0-or-later
//! Threads that last. An engine that shares its work among threads in every
//! one of thousands of steps cannot start them anew each time: on a computer
//! that is busy with other work each start waits its turn, and the step waits
//! for all of them. Here the threads wait between two pieces of work, and who
//! hands work out does it too and waits only for those that have begun: when
//! none gets a turn, it does all by itself. Design:
//! `docs/design/simulation-core.md`, "Threads and memory".

use std::any::Any;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// Work that is handed out: `run` for every number below `count`.
struct Job {
    run: &'static (dyn Fn(usize) + Sync),
    count: usize,
    next: AtomicUsize,
    /// What the first piece that panicked on a helper said.
    fault: Mutex<Option<Fault>>,
}

type Fault = Box<dyn Any + Send>;

impl Job {
    /// Does pieces until none is left.
    fn work(&self) {
        loop {
            let i = self.next.fetch_add(1, Relaxed);
            if i >= self.count {
                return;
            }
            (self.run)(i);
        }
    }

    /// Nobody needs to begin another piece.
    fn stop(&self) {
        self.next.store(self.count, Relaxed);
    }

    /// A piece panicked with `fault`. One is told; another one is let go of
    /// without its end, which may panic again.
    fn fail(&self, fault: Fault) {
        self.stop();
        let mut told = self.fault.lock().unwrap_or_else(PoisonError::into_inner);
        match *told {
            None => *told = Some(fault),
            Some(_) => std::mem::forget(fault),
        }
    }

    fn take_fault(&self) -> Option<Fault> {
        let mut told = self.fault.lock().unwrap_or_else(PoisonError::into_inner);
        told.take()
    }
}

struct Open {
    job: Arc<Job>,
    /// So many threads may still come to help.
    room: usize,
    /// So many are at it.
    inside: usize,
}

#[derive(Default)]
struct Hall {
    open: Vec<Open>,
    /// Threads that were started.
    threads: usize,
}

static HALL: Mutex<Hall> = Mutex::new(Hall {
    open: Vec::new(),
    threads: 0,
});
/// There is work.
static WAKE: Condvar = Condvar::new();
/// Somebody has left.
static LEFT: Condvar = Condvar::new();

/// A panic never happens while the hall is locked, so what is in it is whole.
fn hall() -> MutexGuard<'static, Hall> {
    HALL.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wait(on: &Condvar, hall: MutexGuard<'static, Hall>) -> MutexGuard<'static, Hall> {
    on.wait(hall).unwrap_or_else(PoisonError::into_inner)
}

/// Does `run` for every one of `pieces` on at most `threads` threads, this
/// one among them. In which order, and on which thread, is not known: a piece
/// may not depend on another one. Panics when a piece does, with what that one
/// said. More threads than the computer runs at a time are not taken: they stay
/// until the program ends.
pub fn together<T: Send>(threads: usize, pieces: Vec<T>, run: impl Fn(T) + Sync) {
    let most = threads.min(crate::threads_there());
    let helpers = most.min(pieces.len()).saturating_sub(1);
    if helpers == 0 {
        return pieces.into_iter().for_each(run);
    }
    let count = pieces.len();
    let pieces: Vec<Mutex<Option<T>>> = pieces.into_iter().map(|p| Mutex::new(Some(p))).collect();
    let one = |i: usize| {
        // Every number comes once.
        let own = pieces[i]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        own.into_iter().for_each(&run);
    };
    numbers(helpers, count, &one);
}

fn numbers(helpers: usize, count: usize, run: &(dyn Fn(usize) + Sync)) {
    // SAFETY: only the time it lives is changed. `run` is called by this
    // thread, and by helpers from when they are counted `inside` until they
    // are no longer; before that they let go of the `Job` (`Inside`, also when
    // a piece panics). `Closing` ends this function, also when it panics, only
    // after the job was taken out of the hall, so nobody comes in any more,
    // and nobody is inside. The last `Job` with `run` in it is then the one of
    // this function.
    let run: &'static (dyn Fn(usize) + Sync) = unsafe { std::mem::transmute(run) };
    let job = Arc::new(Job {
        run,
        count,
        next: AtomicUsize::new(0),
        fault: Mutex::new(None),
    });
    let mut open = hall();
    while open.threads < helpers {
        let made = std::thread::Builder::new().name("kangal-crew".into());
        if made.spawn(help).is_err() {
            // Those that are there have to do, or this one alone.
            break;
        }
        open.threads += 1;
    }
    open.open.push(Open {
        job: job.clone(),
        room: helpers,
        inside: 0,
    });
    drop(open);
    (0..helpers).for_each(|_| WAKE.notify_one());
    let closing = Closing(&job);
    job.work();
    drop(closing);
    if let Some(fault) = job.take_fault() {
        std::panic::resume_unwind(fault);
    }
}

/// Takes the job out of the hall and waits for those that are at it.
struct Closing<'a>(&'a Arc<Job>);

impl Drop for Closing<'_> {
    fn drop(&mut self) {
        // After a panic of this thread there may be pieces left.
        self.0.stop();
        let mut hall = hall();
        let mine = |o: &Open| Arc::ptr_eq(&o.job, self.0);
        while let Some(at) = hall.open.iter().position(mine) {
            if hall.open[at].inside == 0 {
                hall.open.swap_remove(at);
                drop(hall);
                if std::thread::panicking() {
                    // What this thread says goes on; the end of another word
                    // may panic too, which would end the program.
                    if let Some(fault) = self.0.take_fault() {
                        std::mem::forget(fault);
                    }
                }
                return;
            }
            hall.open[at].room = 0;
            hall = wait(&LEFT, hall);
        }
    }
}

/// A helper at a job, until it is dropped: then it is counted out whatever has
/// happened, for `Closing` waits for it.
struct Inside(Option<Arc<Job>>);

impl Inside {
    /// Does pieces until none is left.
    fn work(&self) {
        let Some(job) = &self.0 else {
            return;
        };
        let work = std::panic::AssertUnwindSafe(|| job.work());
        if let Err(fault) = std::panic::catch_unwind(work) {
            job.fail(fault);
        }
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        let Some(job) = self.0.take() else {
            return;
        };
        let own = Arc::as_ptr(&job);
        // The hall still has it, so this is never the last one and its place
        // is nobody else's.
        drop(job);
        let mut hall = hall();
        let mine = |o: &&mut Open| std::ptr::eq(Arc::as_ptr(&o.job), own);
        if let Some(open) = hall.open.iter_mut().find(mine) {
            open.inside -= 1;
        }
        LEFT.notify_all();
    }
}

/// The life of a helper.
fn help() {
    let mut here = hall();
    loop {
        let wanted = |o: &&mut Open| o.room > 0 && o.job.next.load(Relaxed) < o.job.count;
        let Some(open) = here.open.iter_mut().find(wanted) else {
            here = wait(&WAKE, here);
            continue;
        };
        open.room -= 1;
        open.inside += 1;
        let inside = Inside(Some(open.job.clone()));
        drop(here);
        inside.work();
        drop(inside);
        here = hall();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_is_done_once_whoever_does_it() {
        for threads in [0, 1, 2, 5, 40] {
            for count in [0, 1, 2, 7, 100] {
                let mut done = vec![0usize; count];
                together(threads, done.iter_mut().enumerate().collect(), |(i, d)| {
                    *d += i + 1;
                });
                assert!(done.iter().enumerate().all(|(i, d)| *d == i + 1));
            }
        }
    }

    /// Several callers at a time, and work inside of work, many times over:
    /// what is borrowed is gone right after each.
    #[test]
    fn callers_do_not_get_into_each_others_way() {
        let caller = |seed: usize| {
            for step in 0..300 {
                let given: Vec<usize> = (0..16).map(|i| seed + step + i).collect();
                let mut out = vec![0; 16];
                together(4, out.iter_mut().zip(&given).collect(), |(o, g)| {
                    let mut inner = [0; 3];
                    together(2, inner.iter_mut().collect(), |i| *i = *g);
                    *o = inner.iter().sum();
                });
                assert!(out.iter().zip(&given).all(|(o, g)| *o == 3 * g));
            }
        };
        std::thread::scope(|scope| {
            for seed in 0..4 {
                scope.spawn(move || caller(seed));
            }
        });
    }

    /// A panic comes out instead of a wait without end, and the threads go on.
    #[test]
    fn a_panic_comes_out() {
        for bad in 0..8 {
            let run = || together(4, (0..8).collect(), |i: i32| assert!(i != bad));
            assert!(std::panic::catch_unwind(run).is_err());
        }
        let sum = AtomicUsize::new(0);
        together(4, (0..8).collect(), |i: usize| {
            sum.fetch_add(i, Relaxed);
        });
        assert_eq!(sum.load(Relaxed), 28);
    }

    /// A panic whose word panics again when it is dropped does not leave the
    /// others waiting for ever.
    #[test]
    fn a_word_that_panics_too_is_no_wait_without_end() {
        struct Bad;
        impl Drop for Bad {
            fn drop(&mut self) {
                if !std::thread::panicking() {
                    panic!("again");
                }
            }
        }
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for _ in 0..20 {
                let run = || {
                    together(4, (0..16).collect(), |i: i32| {
                        std::thread::sleep(std::time::Duration::from_micros(50));
                        if i % 2 == 0 {
                            std::panic::panic_any(Bad);
                        }
                    });
                };
                std::mem::forget(std::panic::catch_unwind(run));
            }
            let _ = tell.send(());
        });
        let long = std::time::Duration::from_secs(60);
        assert!(told.recv_timeout(long).is_ok(), "somebody still waits");
    }

    /// Who hands work out learns what was wrong, not only that something was.
    #[test]
    fn a_panic_says_what_it_said() {
        for bad in 0..8 {
            let run = || {
                together(4, (0..8).collect(), |i: i32| {
                    std::thread::sleep(std::time::Duration::from_micros(200));
                    assert!(i != bad, "piece {i}");
                });
            };
            let said = std::panic::catch_unwind(run).unwrap_err();
            let said = said.downcast_ref::<String>().expect("its text");
            assert_eq!(*said, format!("piece {bad}"));
        }
    }

    /// However many are wished for, no more stay than the computer runs.
    #[test]
    fn no_more_threads_stay_than_there_are() {
        together(100_000, (0..200_000).collect(), |_: u32| {});
        assert!(hall().threads < crate::threads_there().max(2));
    }
}
