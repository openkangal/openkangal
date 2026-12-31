// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a running job tells where it stands and learns that it should stop.
//! See `docs/design/simulation-jobs.md`.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crate::snapshot::{shorten, Note, Stage, LINE_BYTES};
use crate::JobFailure;

/// The smallest change of the fraction that is passed on: a job may report
/// from its innermost loop.
const FRACTION_STEP: f64 = 0.002;

/// Where the notes of a job go, and the flag that asks it to stop.
pub(crate) trait Sink: Sync {
    fn note(&self, note: Note);
    /// The process the job runs in has this number.
    fn process(&self, _id: u32) {}
    fn stop(&self) -> &Arc<AtomicBool>;
}

/// The job's side of its progress and Cancel. Threads of the job may share
/// it by reference.
pub struct Watch<'a> {
    sink: &'a dyn Sink,
    /// The bits of the last fraction passed on; NaN: none in this stage.
    last: AtomicU64,
}

impl<'a> Watch<'a> {
    pub(crate) fn new(sink: &'a dyn Sink) -> Watch<'a> {
        Watch {
            sink,
            last: AtomicU64::new(f64::NAN.to_bits()),
        }
    }

    /// Stage `index` (from 0) of `count` starts. `Err` when the job should
    /// stop, for `?`.
    pub fn stage(&self, name: &str, index: u32, count: u32) -> Result<(), JobFailure> {
        self.check()?;
        self.last.store(f64::NAN.to_bits(), Ordering::Relaxed);
        self.sink.note(Note::Stage(Stage {
            name: shorten(name, LINE_BYTES).to_owned(),
            index,
            count,
        }));
        self.check()
    }

    /// The part of the stage that is done, 0 to 1. Cheap enough to be called
    /// often. `Err` when the job should stop.
    pub fn progress(&self, fraction: f64) -> Result<(), JobFailure> {
        if fraction.is_finite() {
            let fraction = fraction.clamp(0.0, 1.0);
            let last = f64::from_bits(self.last.load(Ordering::Relaxed));
            if last.is_nan() || (fraction - last).abs() >= FRACTION_STEP {
                self.last.store(fraction.to_bits(), Ordering::Relaxed);
                self.sink.note(Note::Fraction(fraction));
            }
        }
        self.check()
    }

    /// Adds a line to the log.
    pub fn log(&self, line: &str) {
        self.sink
            .note(Note::Log(shorten(line, LINE_BYTES).to_owned()));
    }

    /// Whether the job should stop.
    pub fn stopped(&self) -> bool {
        self.sink.stop().load(Ordering::SeqCst)
    }

    /// `Err` when the job should stop, for `?`.
    pub fn check(&self) -> Result<(), JobFailure> {
        if self.stopped() {
            Err(JobFailure::Stopped)
        } else {
            Ok(())
        }
    }

    /// Makes [`stop_asked`] on this thread answer for this job until the
    /// guard is dropped. Done for the thread that runs the job; threads the
    /// job starts call it themselves.
    pub fn install(&self) -> StopInstalled {
        let before = STOP.with(|s| s.replace(Some(self.sink.stop().clone())));
        StopInstalled { before }
    }
}

thread_local! {
    static STOP: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// Whether the job running on this thread should stop: a plain function for
/// code that takes one, such as the mesher. False outside a job.
pub fn stop_asked() -> bool {
    STOP.with(|s| {
        s.borrow()
            .as_ref()
            .is_some_and(|f| f.load(Ordering::SeqCst))
    })
}

/// Keeps [`stop_asked`] connected (see [`Watch::install`]).
#[must_use = "the connection ends when this is dropped"]
pub struct StopInstalled {
    before: Option<Arc<AtomicBool>>,
}

impl Drop for StopInstalled {
    fn drop(&mut self) {
        let before = self.before.take();
        STOP.with(|s| {
            s.replace(before);
        });
    }
}
