// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loops on several threads. How a loop is cut into pieces does not depend on
//! how many threads there are, and sums are added piece by piece in order: every
//! computer gets the same numbers.

use std::sync::Mutex;

/// Numbers in a piece.
const PIECE: usize = 4096;
/// Operations that are worth a thread: well above what it takes to start one.
const ENOUGH: usize = 1_500_000;

/// Operations to find the wall nearest to a point, roughly.
pub(crate) const TO_WALL: usize = 5_000;

/// Threads for `operations`.
fn threads(operations: usize) -> usize {
    (operations / ENOUGH).min(kangal_limits::threads()).max(1)
}

/// Calls `run` for every piece of `length` values with the number of its first
/// one. `work`: operations for one value, roughly.
pub(crate) fn pieces<T: Send>(
    values: &mut [T],
    length: usize,
    work: usize,
    run: impl Fn(usize, &mut [T]) + Sync,
) {
    let count = values.len().div_ceil(length);
    let threads = threads(values.len() * work).min(count);
    let share = count.div_ceil(threads.max(1)).max(1) * length;
    let all = |first: usize, part: &mut [T]| {
        for (k, piece) in part.chunks_mut(length).enumerate() {
            run(first + k * length, piece);
        }
    };
    if threads < 2 {
        return all(0, values);
    }
    let all = &all;
    std::thread::scope(|scope| {
        for (k, part) in values.chunks_mut(share).enumerate() {
            scope.spawn(move || all(k * share, part));
        }
    });
}

/// Sets every value to what `of` gives for its number.
pub(crate) fn fill<T: Send>(values: &mut [T], work: usize, of: impl Fn(usize) -> T + Sync) {
    pieces(values, PIECE, work, |first, piece| {
        for (k, v) in piece.iter_mut().enumerate() {
            *v = of(first + k);
        }
    });
}

/// `of` for the numbers below `count`.
pub(crate) fn collect<T: Send + Clone + Default>(
    count: usize,
    work: usize,
    of: impl Fn(usize) -> T + Sync,
) -> Vec<T> {
    let mut out = vec![T::default(); count];
    fill(&mut out, work, of);
    out
}

/// The same where one value may take far longer than another, as the way to the nearest wall:
/// each thread takes the next few as soon as it is done with its last.
pub(crate) fn ask<T: Send + Clone + Default>(
    count: usize,
    work: usize,
    of: impl Fn(usize) -> T + Sync,
) -> Vec<T> {
    const FEW: usize = 64;
    let mut out = vec![T::default(); count];
    let threads = threads(count * work).min(count.div_ceil(FEW));
    if threads < 2 {
        out.iter_mut().enumerate().for_each(|(i, v)| *v = of(i));
        return out;
    }
    let open = Mutex::new(out.chunks_mut(FEW).enumerate());
    // The lock is given back before the piece is worked on.
    let next = || open.lock().unwrap_or_else(|e| e.into_inner()).next();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some((k, piece)) = next() {
                    for (i, v) in piece.iter_mut().enumerate() {
                        *v = of(k * FEW + i);
                    }
                }
            });
        }
    });
    out
}

/// The sum of `of` over the numbers below `count`.
pub(crate) fn sum(count: usize, work: usize, of: impl Fn(usize) -> f64 + Sync) -> f64 {
    let mut parts = vec![0.0; count.div_ceil(PIECE)];
    pieces(&mut parts, 1, work * PIECE, |k, part| {
        let range = k * PIECE..((k + 1) * PIECE).min(count);
        part[0] = range.map(&of).sum();
    });
    parts.iter().sum()
}

#[cfg(test)]
#[path = "parallel_tests.rs"]
mod tests;
