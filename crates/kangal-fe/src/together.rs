// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several iterative solutions at the same time: one alone uses little more
//! than one processor. Design: `docs/design/simulation-core.md`, "Iterative
//! solution".

use kangal_linsolve::place::log;
use kangal_linsolve::SolveError;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

/// Solutions at the same time: each needs vectors of its own, and more would
/// only wait for the memory.
const AT_ONCE: usize = 6;
/// How often the caller is asked whether to stop.
const PAUSE: Duration = Duration::from_millis(5);

/// `solve` of every right side, in order. `solve` gets the question whether
/// to stop; `stopped` itself is only asked on the calling thread.
pub(crate) fn together(
    sides: &[Vec<f64>],
    stopped: &dyn Fn() -> bool,
    solve: impl Fn(&[f64], &dyn Fn() -> bool) -> Result<Vec<f64>, SolveError> + Sync,
) -> Result<Vec<Vec<f64>>, SolveError> {
    let at_once = kangal_limits::threads().min(AT_ONCE);
    if at_once < 2 || sides.len() < 2 {
        return sides.iter().map(|b| solve(b, stopped)).collect();
    }
    let stop = AtomicBool::new(false);
    let mut out = Vec::with_capacity(sides.len());
    for sides in sides.chunks(at_once) {
        let solved: Vec<_> = std::thread::scope(|scope| {
            let (solve, stop) = (&solve, &stop);
            let start = |i: usize| {
                let one = move || (solve(&sides[i], &|| stop.load(Relaxed)), log::take());
                scope.spawn(one)
            };
            let all: Vec<_> = (0..sides.len()).map(start).collect();
            while !all.iter().all(|one| one.is_finished()) {
                if stopped() {
                    stop.store(true, Relaxed);
                }
                std::thread::sleep(PAUSE);
            }
            (all.into_iter())
                .map(|one| one.join().expect("no solution panics"))
                .map(|(solved, told)| {
                    // The caller tells what its threads did.
                    log::add(told);
                    solved
                })
                .collect()
        });
        for one in solved {
            out.push(one?);
        }
    }
    Ok(out)
}
