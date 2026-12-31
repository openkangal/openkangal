// SPDX-License-Identifier: AGPL-3.0-or-later
//! Running a graph within a time or until it is cancelled
//! (docs/design/artisan-core.md §10).

use super::*;
use kangal_artisan::{CancelToken, Executor};
use std::cell::{Cell, RefCell};

/// The error of a graph stopped by Cancel in the front end's progress
/// dialog: the feature is left not updated, like those after it.
pub const INTERRUPTED: &str = "the update was interrupted";

/// How long a graph may run where nobody can cancel it, in milliseconds
/// ([`at_once`], artisan-core.md §10): in a frame of the window. An update has
/// no limit, it has a Cancel.
pub const TIME_BUDGET_MS: f64 = 10_000.0;

/// One cache for every graph: its keys are made of what a node reads, never of
/// which graph it is in. Shared by all threads: a long operation updates the
/// part on a worker thread of its own, and the canvas's report on the window's
/// thread must find what that update ran, not run every node again. One
/// evaluation holds it at a time; an evaluation never starts another, so it is
/// never taken twice.
fn executor() -> std::sync::MutexGuard<'static, Executor> {
    static EXECUTOR: std::sync::OnceLock<std::sync::Mutex<Executor>> = std::sync::OnceLock::new();
    EXECUTOR
        .get_or_init(|| std::sync::Mutex::new(Executor::new(4096)))
        .lock()
        // A panic inside a node leaves the cache as it was: go on with it.
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Lets go of what the nodes of all graphs gave; the next run makes it again.
pub(crate) fn forget() {
    executor().clear();
}

thread_local! {
    /// How long one evaluation may run on this thread (milliseconds).
    pub(super) static BUDGET: Cell<f64> = const { Cell::new(f64::INFINITY) };
    /// The evaluation running now: its token and when it must stop.
    static RUNNING: RefCell<Option<(CancelToken, f64)>> = const { RefCell::new(None) };
}

/// Sets how long one evaluation of a graph may run on this thread, in
/// milliseconds, for an answer that must come at once; without it a graph
/// runs to its end. The feature of a graph that runs longer keeps the
/// result it had, says why and waits for Update. Returns the budget it
/// replaces.
pub fn set_time_budget(ms: f64) -> f64 {
    BUDGET.with(|b| b.replace(ms))
}

/// The executor's clock while a graph runs: the time, and past the
/// deadline it cancels the run. The executor reads it before and after
/// each node it runs, so a run stops at the next node; a single node is
/// bounded by `Limits`. No thread, no timer: on a target without a clock
/// (a browser without an installed timer) there is no deadline.
fn deadline_clock() -> f64 {
    let now = crate::platform::now_ms().unwrap_or(0.0);
    RUNNING.with(|r| {
        if let Some((token, deadline)) = &*r.borrow() {
            // Cancel in the front end's progress dialog stops the graph at
            // the next node too (long-operations.md).
            if now >= *deadline || crate::progress::cancelled() {
                token.cancel();
            }
        }
    });
    now
}

/// Runs `graph` with the thread's executor, stopped at the thread's time
/// budget.
pub(super) fn run_bounded(graph: &kangal_artisan::Graph) -> kangal_artisan::Evaluation {
    run_within(graph, false, BUDGET.with(Cell::get))
}

/// Runs `graph` for the canvas: with the shared executor, or with `fresh` on
/// an executor of its own, so every node runs again and its time is measured
/// (the canvas's profiler).
pub fn run_graph(graph: &kangal_artisan::Graph, fresh: bool) -> kangal_artisan::Evaluation {
    run_within(graph, fresh, BUDGET.with(Cell::get))
}

/// `f`, whose graphs must answer at once: nobody can cancel them.
pub fn at_once<T>(f: impl FnOnce() -> T) -> T {
    struct Back(f64);
    impl Drop for Back {
        fn drop(&mut self) {
            set_time_budget(self.0);
        }
    }
    let _back = Back(set_time_budget(TIME_BUDGET_MS));
    f()
}

fn run_within(graph: &kangal_artisan::Graph, fresh: bool, most: f64) -> kangal_artisan::Evaluation {
    let cancel = CancelToken::new();
    let run = |e: &mut Executor| {
        // The deadline counts from when the run has the cache, not from
        // the wait for it.
        let deadline = crate::platform::now_ms().map(|now| now + most);
        RUNNING.with(|r| *r.borrow_mut() = deadline.map(|d| (cancel.clone(), d)));
        e.clock = deadline.map(|_| deadline_clock as fn() -> f64);
        e.run(registry(), graph, &cancel)
    };
    let ev = if fresh {
        run(&mut Executor::new(graph.nodes.len().max(1)))
    } else {
        run(&mut executor())
    };
    RUNNING.with(|r| *r.borrow_mut() = None);
    ev
}
