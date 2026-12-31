// SPDX-License-Identifier: AGPL-3.0-or-later
//! The state of one job, shared by its handle and by what runs it.
//! See `docs/design/simulation-jobs.md`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::error::Fault;
use crate::runner::Waker;
use crate::snapshot::{LogTail, Note, Phase, Snapshot, Stage};
use crate::watch::Sink;
use crate::JobError;

struct State<T> {
    phase: Phase,
    stage: Option<Stage>,
    fraction: Option<f64>,
    process: Option<u32>,
    log: LogTail,
    outcome: Option<Result<T, JobError>>,
}

impl<T> State<T> {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            phase: self.phase,
            stage: self.stage.clone(),
            fraction: self.fraction,
            process: self.process,
            log: self.log.lines(),
        }
    }

    fn end(&mut self, outcome: Result<T, Fault>) {
        self.phase = Phase::Finished;
        self.outcome = Some(outcome.map_err(|f| JobError {
            kind: f.kind,
            detail: f.detail,
            stage: self.stage.clone(),
            log: self.log.lines(),
        }));
    }
}

pub(crate) struct Shared<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
    stop: Arc<AtomicBool>,
    waker: Option<Waker>,
}

impl<T> Shared<T> {
    pub fn new(waker: Option<Waker>) -> Shared<T> {
        Shared {
            state: Mutex::new(State {
                phase: Phase::Queued,
                stage: None,
                fraction: None,
                process: None,
                log: LogTail::default(),
                outcome: None,
            }),
            changed: Condvar::new(),
            stop: Arc::default(),
            waker,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        // No change is made in two steps, so the state of a panicked holder
        // is whole.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the state, then tells the waiting and the front end.
    fn change(&self, f: impl FnOnce(&mut State<T>)) {
        f(&mut self.lock());
        self.changed.notify_all();
        if let Some(wake) = &self.waker {
            wake();
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.lock().snapshot()
    }

    pub fn finished(&self) -> bool {
        self.lock().phase == Phase::Finished
    }

    pub fn take(&self) -> Option<Result<T, JobError>> {
        self.lock().outcome.take()
    }

    /// Asks the job to stop; one that still waits is over at once.
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if self.lock().phase == Phase::Queued {
            self.change(|s| {
                if s.phase == Phase::Queued {
                    s.end(Err(Fault::cancelled()));
                }
            });
        }
    }

    /// The job's turn has come. False: it was cancelled while it waited.
    pub fn begin(&self) -> bool {
        if self.stop.load(Ordering::SeqCst) {
            self.cancel();
        }
        let mut begun = false;
        self.change(|s| {
            if s.phase == Phase::Queued {
                s.phase = Phase::Running;
                begun = true;
            }
        });
        begun
    }

    /// The job is over. After a Cancel that is all the caller hears, also
    /// when the job finished in the same moment.
    pub fn finish(&self, outcome: Result<T, Fault>) {
        self.change(|s| {
            s.end(if self.stop.load(Ordering::SeqCst) {
                Err(Fault::cancelled())
            } else {
                outcome
            });
        });
    }

    /// Waits until the job is over.
    pub fn wait(&self) {
        let mut state = self.lock();
        while state.phase != Phase::Finished {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Waits for a change, at most `limit`.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn wait_change(&self, limit: Duration) -> Snapshot {
        let state = self.lock();
        if state.phase == Phase::Finished {
            return state.snapshot();
        }
        self.changed
            .wait_timeout(state, limit)
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .snapshot()
    }
}

impl<T: Send> Sink for Shared<T> {
    fn note(&self, note: Note) {
        self.change(|s| match note {
            Note::Stage(stage) => {
                s.stage = Some(stage);
                s.fraction = None;
            }
            Note::Fraction(f) => s.fraction = Some(f),
            Note::Log(line) => s.log.push(line),
        });
    }

    fn process(&self, id: u32) {
        self.change(|s| s.process = Some(id));
    }

    fn stop(&self) -> &Arc<AtomicBool> {
        &self.stop
    }
}
