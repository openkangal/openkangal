// SPDX-License-Identifier: AGPL-3.0-or-later
//! Work on pieces of a list side by side. The pieces never depend on how
//! many threads there are, so every computer gets the same numbers.

use std::sync::Mutex;

pub use kangal_geom::parallel::map;

/// Below this many values a loop is done before threads have started.
pub const WORTH: usize = 40_000;

/// The same for loops of an addition or two for each value.
const WORTH_LIGHT: usize = 1 << 20;

/// Changes `data` in pieces of `size`: `f(number of the piece, piece)`.
pub fn pieces<T: Send>(data: &mut [T], size: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    over(data, size, WORTH, f);
}

/// [`pieces`] for so little work on each value that only long lists gain.
pub fn light<T: Send>(data: &mut [T], size: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    over(data, size, WORTH_LIGHT, f);
}

fn over<T: Send>(data: &mut [T], size: usize, worth: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if data.len() < worth {
        for (n, piece) in data.chunks_mut(size.max(1)).enumerate() {
            f(n, piece);
        }
        return;
    }
    let own: Vec<Mutex<&mut [T]>> = data.chunks_mut(size.max(1)).map(Mutex::new).collect();
    map(own.len(), |n| {
        f(n, &mut own[n].lock().expect("each piece is taken once"))
    });
}

/// The sum of a light `f(range)` over ranges that cover `0..n`; the same bits for any
/// number of threads.
pub fn sum(n: usize, f: impl Fn(std::ops::Range<usize>) -> f64 + Sync) -> f64 {
    const RANGE: usize = 1 << 16;
    let range = |k: usize| k * RANGE..((k + 1) * RANGE).min(n);
    let count = n.div_ceil(RANGE);
    if n < WORTH_LIGHT {
        return (0..count).map(|k| f(range(k))).sum();
    }
    map(count, |k| f(range(k))).into_iter().sum()
}
