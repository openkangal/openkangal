// SPDX-License-Identifier: AGPL-3.0-or-later
//! A job that is computed on another computer. This crate knows no network:
//! what carries the bytes there and back is an [`Elsewhere`], and
//! [`compute`] is what the other side does with them.
//! See `docs/design/other-computers.md`.

use std::fmt::Debug;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::error::Fault;
use crate::process::supervise;
use crate::snapshot::{shorten, Note, Stage, LINE_BYTES};
use crate::watch::Sink;
use crate::{ErrorKind, Program};

/// What is told of a job on its way, and whether it is to stop.
pub trait Seen: Sync {
    fn stage(&self, stage: Stage);
    fn fraction(&self, fraction: f64);
    fn log(&self, line: &str);
    fn stopped(&self) -> bool;
}

/// Another computer. `run` is given the name of the job and its encoded
/// input, and gives the encoded output. It returns soon once `seen` says that
/// the job is to stop.
pub trait Elsewhere: Debug + Send + Sync {
    fn run(
        &self,
        job: &str,
        input: Vec<u8>,
        seen: &dyn Seen,
    ) -> Result<Vec<u8>, (ErrorKind, String)>;
}

/// The side of the program that asked.
pub(crate) struct Asking<'a> {
    pub sink: &'a dyn Sink,
    pub closing: &'a AtomicBool,
}

impl Seen for Asking<'_> {
    fn stage(&self, stage: Stage) {
        self.sink.note(Note::Stage(stage));
    }

    fn fraction(&self, fraction: f64) {
        if fraction.is_finite() {
            self.sink.note(Note::Fraction(fraction.clamp(0.0, 1.0)));
        }
    }

    fn log(&self, line: &str) {
        let line = shorten(line, LINE_BYTES).to_owned();
        self.sink.note(Note::Log(line));
    }

    fn stopped(&self) -> bool {
        self.closing.load(Ordering::SeqCst) || self.sink.stop().load(Ordering::SeqCst)
    }
}

/// The side that computes: passes on what the worker reports.
struct Passing<'a> {
    seen: &'a dyn Seen,
    stop: Arc<AtomicBool>,
}

impl Sink for Passing<'_> {
    fn note(&self, note: Note) {
        match note {
            Note::Stage(stage) => self.seen.stage(stage),
            Note::Fraction(f) => self.seen.fraction(f),
            Note::Log(line) => self.seen.log(&line),
        }
    }

    fn stop(&self) -> &Arc<AtomicBool> {
        if self.seen.stopped() {
            self.stop.store(true, Ordering::SeqCst);
        }
        &self.stop
    }
}

/// Computes the encoded job `name` in a worker of `program` and waits for it.
/// A job the worker does not know is refused there.
pub fn compute(
    program: &Program,
    name: &str,
    input: Vec<u8>,
    seen: &dyn Seen,
) -> Result<Vec<u8>, (ErrorKind, String)> {
    let sink = Passing {
        seen,
        stop: Arc::default(),
    };
    let closing = AtomicBool::new(false);
    supervise(program, name, input, &sink, &closing)
        .map_err(|Fault { kind, detail }| (kind, detail))
}
