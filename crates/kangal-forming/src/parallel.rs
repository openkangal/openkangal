// SPDX-License-Identifier: AGPL-3.0-or-later
//! Work on many alike by several threads. Each writes into its own, and sums
//! are taken afterwards in order, so the numbers do not depend on how many
//! threads there are.

/// Fewer than this many are not worth another thread.
const PAYS: usize = 500;

pub(crate) fn threads(asked: Option<usize>, work: usize) -> usize {
    match asked {
        Some(n) => n.max(1),
        None => kangal_limits::threads().min(work / PAYS).max(1),
    }
}

/// Does `run(i, item)` for every item.
pub(crate) fn each<T: Send>(threads: usize, items: &mut [T], run: impl Fn(usize, &mut T) + Sync) {
    let all = |first: usize, part: &mut [T]| {
        for (i, item) in part.iter_mut().enumerate() {
            run(first + i, item);
        }
    };
    if threads < 2 || items.len() < 2 {
        return all(0, items);
    }
    let size = items.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let all = &all;
        let mut parts = items.chunks_mut(size).enumerate();
        // The caller is one of them.
        let own = parts.next();
        for (t, part) in parts {
            scope.spawn(move || all(t * size, part));
        }
        if let Some((_, part)) = own {
            all(0, part);
        }
    });
}
