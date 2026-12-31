// SPDX-License-Identifier: AGPL-3.0-or-later
//! Work on whole slabs of bricks side by side. No slab needs what another writes, so the
//! numbers are the same for any count of threads.

/// Values worth threads: well above what it takes to start them.
const ENOUGH: usize = 200_000;

/// Calls `run` for each slab of `size` values of the three fields, with its number.
pub(crate) fn slabs(
    of: &mut [Vec<f64>; 3],
    size: usize,
    run: impl Fn(usize, [&mut [f64]; 3]) + Sync,
) {
    let [a, b, c] = of;
    let count = a.len() / size;
    let threads = match a.len() < ENOUGH {
        true => 1,
        false => kangal_limits::threads().clamp(1, count.max(1)),
    };
    let share = count.div_ceil(threads).max(1);
    let all = |first: usize, a: &mut [f64], b: &mut [f64], c: &mut [f64]| {
        let own = a.chunks_mut(size).zip(b.chunks_mut(size));
        for (k, ((x, y), z)) in own.zip(c.chunks_mut(size)).enumerate() {
            run(first + k, [x, y, z]);
        }
    };
    if threads < 2 {
        return all(0, a, b, c);
    }
    let all = &all;
    std::thread::scope(|scope| {
        let own = a
            .chunks_mut(share * size)
            .zip(b.chunks_mut(share * size))
            .zip(c.chunks_mut(share * size));
        for (k, ((x, y), z)) in own.enumerate() {
            scope.spawn(move || all(k * share, x, y, z));
        }
    });
}
