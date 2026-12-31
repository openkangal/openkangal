// SPDX-License-Identifier: AGPL-3.0-or-later
//! The elements worked out on several threads and taken in their order, so
//! every computer adds the same numbers in the same way.

/// Elements a thread works out before the results are taken.
const PIECE: usize = 128;

/// `take(i, work(i))` for every `i` below `count`, rising.
pub(super) fn in_order<T: Send>(
    count: usize,
    work: impl Fn(usize) -> T + Sync,
    mut take: impl FnMut(usize, T),
) {
    let threads = kangal_limits::threads();
    let batch = PIECE * threads;
    if threads < 2 || count < 2 * PIECE {
        (0..count).for_each(|i| take(i, work(i)));
        return;
    }
    let mut begin = 0;
    while begin < count {
        let end = (begin + batch).min(count);
        let done: Vec<Vec<T>> = std::thread::scope(|scope| {
            let work = &work;
            let run = |from: usize| {
                scope.spawn(move || (from..(from + PIECE).min(end)).map(work).collect())
            };
            let all: Vec<_> = (begin..end).step_by(PIECE).map(run).collect();
            (all.into_iter())
                .map(|one| one.join().expect("no element panics"))
                .collect()
        });
        for (i, one) in (begin..).zip(done.into_iter().flatten()) {
            take(i, one);
        }
        begin = end;
    }
}
