// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading a field between the middles of its voxels, in a straight line along
//! each axis, and the transpose of it.

use glam::DVec3;

/// The voxels around the place `at` (in voxels from the middle of the first)
/// with their weights, which add up to 1 inside the grid.
pub(crate) fn around(dims: [usize; 3], at: DVec3) -> impl Iterator<Item = (usize, f64)> {
    let base = at.floor();
    let part = at - base;
    (0..8).filter_map(move |n: usize| {
        let (mut index, mut weight, mut step) = (0, 1.0, 1);
        for a in 0..3 {
            let up = n >> a & 1 == 1;
            let place = base[a] + f64::from(u8::from(up));
            weight *= if up { part[a] } else { 1.0 - part[a] };
            if weight < 1e-9 || place < 0.0 || place >= dims[a] as f64 {
                return None;
            }
            index += step * place as usize;
            step *= dims[a];
        }
        Some((index, weight))
    })
}

/// The value at `at`; nothing lies outside the grid.
pub(crate) fn read(dims: [usize; 3], values: &[f32], at: DVec3) -> f32 {
    let all = around(dims, at).map(|(n, w)| w * f64::from(values[n]));
    all.sum::<f64>() as f32
}

/// Gives `value` back to where [`read`] took it from.
pub(crate) fn spread(dims: [usize; 3], to: &mut [f32], at: DVec3, value: f32) {
    for (n, w) in around(dims, at) {
        to[n] += (w * f64::from(value)) as f32;
    }
}
