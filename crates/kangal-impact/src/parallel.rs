// SPDX-License-Identifier: AGPL-3.0-or-later
//! Work on the elements by several threads. Every element writes into places
//! of its own, and sums are taken afterwards in the order of the elements, so
//! the numbers do not depend on how many threads there are.

/// Elements times points for which a thread pays: some milliseconds a step.
/// Every step waits for the last of its threads several times, and on a busy
/// computer each wait lasts far longer than the work of a small study.
const PAYS: usize = 2000;

/// Pieces for each thread.
const PIECES: usize = 4;

/// How many threads are used for `work` points.
pub(crate) fn threads(asked: Option<usize>, work: usize) -> usize {
    match asked {
        Some(n) => n.max(1),
        None => kangal_limits::threads().min(work / PAYS).max(1),
    }
}

/// Does `run(i, a, b)` for every `i`, `a` and `b` being the pieces number `i`
/// of `sizes` entries of the two lists.
pub(crate) fn each<A: Send, B: Send>(
    threads: usize,
    (a, b): (&mut [A], &mut [B]),
    sizes: [usize; 2],
    run: impl Fn(usize, &mut [A], &mut [B]) + Sync,
) {
    let count = a.len() / sizes[0];
    let all = |first: usize, a: &mut [A], b: &mut [B]| {
        let pieces = a
            .chunks_exact_mut(sizes[0])
            .zip(b.chunks_exact_mut(sizes[1]));
        for (i, (a, b)) in pieces.enumerate() {
            run(first + i, a, b);
        }
    };
    if threads < 2 || count < 2 {
        return all(0, a, b);
    }
    // More pieces than threads: one that gets no turn for a while leaves the
    // others less to wait for.
    let part = count.div_ceil(PIECES * threads);
    let parts = a
        .chunks_mut(part * sizes[0])
        .zip(b.chunks_mut(part * sizes[1]))
        .enumerate();
    kangal_limits::together(threads, parts.collect(), |(t, (a, b))| all(t * part, a, b));
}
