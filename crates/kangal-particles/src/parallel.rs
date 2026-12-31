// SPDX-License-Identifier: AGPL-3.0-or-later
//! Work on the particles by several threads. Every particle writes into
//! places of its own, so the numbers do not depend on how many threads there
//! are; sums over all are taken afterwards, one after the other.

/// So much work, in contacts looked at, pays for a thread: waking one costs
/// some hundredths of a millisecond in every step.
const PAYS: usize = 20_000;
/// Pieces for each thread: one that gets no turn for a while leaves the others
/// less to wait for.
const PIECES: usize = 4;

/// How many threads are used for `work` contacts.
pub(crate) fn threads(asked: Option<usize>, work: usize) -> usize {
    match asked {
        Some(n) => n.max(1),
        None => kangal_limits::threads().min(work / PAYS).max(1),
    }
}

/// `run(i, out[i])` for every `i`.
pub(crate) fn each<T: Send>(threads: usize, out: &mut [T], run: impl Fn(usize, &mut T) + Sync) {
    if threads < 2 || out.len() < 2 {
        out.iter_mut().enumerate().for_each(|(i, o)| run(i, o));
        return;
    }
    let part = out.len().div_ceil(PIECES * threads);
    let parts = out.chunks_mut(part).enumerate();
    kangal_limits::together(threads, parts.collect(), |(t, own)| {
        for (i, o) in own.iter_mut().enumerate() {
            run(t * part + i, o);
        }
    });
}

/// `run(i, row, one[i])` for every `i`, the row being the entries
/// `starts[i]..starts[i + 1]` of `rows`. The pieces have about as many
/// entries each.
pub(crate) fn rows<R: Send, T: Send>(
    threads: usize,
    starts: &[u32],
    rows: &mut [R],
    one: &mut [T],
    run: impl Fn(usize, &mut [R], &mut T) + Sync,
) {
    let count = one.len();
    let all = |first: usize, mut rows: &mut [R], one: &mut [T]| {
        for (k, o) in one.iter_mut().enumerate() {
            let i = first + k;
            let own = (starts[i + 1] - starts[i]) as usize;
            let (row, rest) = std::mem::take(&mut rows).split_at_mut(own);
            rows = rest;
            run(i, row, o);
        }
    };
    if threads < 2 || count < 2 {
        all(0, rows, one);
        return;
    }
    // A particle without neighbours is work too.
    let weight = |i: usize| starts[i] as usize + 4 * i;
    let whole = weight(count);
    let pieces = PIECES * threads;
    let mut parts = Vec::with_capacity(pieces);
    let (mut rows, mut one, mut first) = (rows, one, 0);
    for t in 1..=pieces {
        let wanted = whole * t / pieces;
        let mut end = first;
        while end < count && (t == pieces || weight(end) < wanted) {
            end += 1;
        }
        let entries = (starts[end] - starts[first]) as usize;
        let (row, rest) = std::mem::take(&mut rows).split_at_mut(entries);
        let (own, others) = std::mem::take(&mut one).split_at_mut(end - first);
        (rows, one) = (rest, others);
        parts.push((first, row, own));
        first = end;
    }
    kangal_limits::together(threads, parts, |(first, row, own)| all(first, row, own));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_worked_on_once_whatever_the_threads() {
        // Rows of 0, 1, 2, 3, 0, 1, ... entries.
        let mut starts = vec![0u32];
        for i in 0..101u32 {
            starts.push(starts[i as usize] + i % 4);
        }
        let whole = starts[101] as usize;
        for threads in [1, 2, 3, 7, 200] {
            let mut entries = vec![0usize; whole];
            let mut ones = vec![0usize; 101];
            rows(threads, &starts, &mut entries, &mut ones, |i, row, one| {
                row.iter_mut().for_each(|e| *e += i + 1);
                *one += 10 * i + row.len();
            });
            for i in 0..101 {
                assert_eq!(ones[i], 10 * i + i % 4);
                let own = starts[i] as usize..starts[i + 1] as usize;
                assert!(entries[own].iter().all(|e| *e == i + 1));
            }
            let mut out = vec![0usize; 57];
            each(threads, &mut out, |i, o| *o += i);
            assert!(out.iter().enumerate().all(|(i, o)| i == *o));
        }
    }
}
