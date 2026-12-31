// SPDX-License-Identifier: AGPL-3.0-or-later
//! Work spread over the machine's threads, with a result that does not
//! depend on how many there are (docs/design/large-documents.md).

use std::sync::atomic::{AtomicUsize, Ordering};

/// The threads working for a [`map`] now, beside the ones that called it.
static BUSY: AtomicUsize = AtomicUsize::new(0);

/// The stack of a worker: as large as that of the thread of a long
/// operation, the kernel recurses deeply on some inputs. Only what is used
/// takes memory.
const STACK: usize = 64 * 1024 * 1024;

/// How many threads a [`map`] called now would use at most: those it may
/// (`kangal_limits`) and that are not at work for another one (a map inside a
/// map does not multiply the threads, but takes up those the outer one has
/// done with), one where the platform has none.
pub fn threads() -> usize {
    if cfg!(target_arch = "wasm32") {
        return 1;
    }
    kangal_limits::threads()
        .min(16)
        .saturating_sub(BUSY.load(Ordering::Relaxed))
        .max(1)
}

/// Counts a worker as busy until dropped.
struct Busy;

impl Busy {
    fn new() -> Busy {
        BUSY.fetch_add(1, Ordering::Relaxed);
        Busy
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.fetch_sub(1, Ordering::Relaxed);
    }
}

/// `f` of `0..n`, in order. The items are handed out one at a time, so a
/// slow one holds one thread only; every item is computed on its own, so
/// the result is that of the plain loop.
pub fn map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    run(n, None, || (), |(), k| f(k))
}

/// [`map`] when that is worth it, else the plain loop: starting the threads
/// costs more than a few intersections of planes and cylinders.
pub fn map_if<T: Send>(worth: bool, n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    if worth {
        map(n, f)
    } else {
        (0..n).map(f).collect()
    }
}

/// Whether what is done for each face (or edge) of `solid` is worth
/// spreading: some of its faces are searched step by step.
pub fn worth_threads(solid: &crate::brep::Solid) -> bool {
    use crate::surface::Surface;
    let slow = |f: &&crate::brep::Face| {
        matches!(
            f.surface,
            Surface::Bspline(_) | Surface::Sweep(_) | Surface::Extrusion(_)
        )
    };
    solid.faces.iter().filter(slow).take(2).count() > 1
}

/// [`map`] with the items started in `order` (a permutation of `0..n`: the
/// slow ones first keep the threads busy to the end); the result is still
/// in the order of `0..n`.
pub fn map_in_order<T: Send>(order: &[usize], f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    run(order.len(), Some(order), || (), |(), k| f(k))
}

/// [`map`] with a worker state made once per thread by `state` (evaluators
/// with their buffers).
pub fn map_with<S, T: Send>(
    n: usize,
    state: impl Fn() -> S + Sync,
    f: impl Fn(&mut S, usize) -> T + Sync,
) -> Vec<T> {
    run(n, None, state, f)
}

fn run<S, T: Send>(
    n: usize,
    order: Option<&[usize]>,
    state: impl Fn() -> S + Sync,
    f: impl Fn(&mut S, usize) -> T + Sync,
) -> Vec<T> {
    let workers = threads().min(n);
    if workers <= 1 {
        let mut s = state();
        return (0..n).map(|k| f(&mut s, k)).collect();
    }
    let next = AtomicUsize::new(0);
    let check = crate::interrupt::carried();
    let work = || {
        let _guard = check.install();
        let mut s = state();
        let mut got = Vec::new();
        loop {
            let k = next.fetch_add(1, Ordering::Relaxed);
            if k >= n {
                break got;
            }
            let k = order.map_or(k, |o| o[k]);
            got.push((k, f(&mut s, k)));
        }
    };
    let mut parts: Vec<(usize, T)> = std::thread::scope(|scope| {
        let work = &work;
        // This thread works too; a thread that cannot be made is done
        // without.
        let handles: Vec<_> = (1..workers)
            .filter_map(|_| {
                let busy = Busy::new();
                std::thread::Builder::new()
                    .stack_size(STACK)
                    .spawn_scoped(scope, move || {
                        let _busy = busy;
                        work()
                    })
                    .ok()
            })
            .collect();
        let mut parts = work();
        for w in handles {
            // The panic of an item goes on, as in the plain loop.
            parts.extend(w.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
        }
        parts
    });
    parts.sort_unstable_by_key(|p| p.0);
    parts.into_iter().map(|p| p.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_results_come_in_order_also_from_a_map_in_a_map() {
        let order: Vec<usize> = (0..100).rev().collect();
        let got = map_in_order(&order, |k| map(5, |j| k * j).into_iter().sum::<usize>());
        assert_eq!(got, (0..100).map(|k| k * 10).collect::<Vec<_>>());
    }
}
