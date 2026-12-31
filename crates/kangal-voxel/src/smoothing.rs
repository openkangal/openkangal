// SPDX-License-Identifier: AGPL-3.0-or-later
//! Takes the noise out of stored distances (docs/design/voxel-grid.md,
//! *Smoothing*).
//!
//! The new distance of a voxel is a mean over its neighbours of what each
//! says about it: its own distance and the way between the two along the
//! mean of both surface directions. That is exact for a flat face. On a
//! round one the plain mean shrinks and the tangent planes grow it by the
//! same amount, so their middle keeps it. Neighbours that belong to a face
//! of another direction do not count, which keeps the edges.

use crate::sparse::{brick_dims, BRICK_CELLS, INSIDE, OUTSIDE};
use crate::{threads, Samples, Sparse, BRICK};
use glam::Vec3;

/// The widest smoothing, in voxels.
pub const MOST: f64 = 3.0;

/// The widest of one pass, in voxels.
const PASS: f64 = 1.0;
/// Voxels looked at on each side in a pass.
const SIDE: usize = 2;
/// A brick with its surroundings.
const WIDE: usize = BRICK + 2 * SIDE;
/// Directions whose cosine is less belong to another face.
const SAME_FACE: f32 = 0.6;

/// Smooths `grid` by `amount`, the reach (standard deviation) of the mean in
/// mm; more than [`MOST`] voxels is taken as that, no number as none. The
/// volume stays. Once `stopped` the grid is left as far as it came.
pub fn smooth(grid: &mut Sparse, amount: f64, stopped: &(dyn Fn() -> bool + Sync)) {
    if amount.is_nan() || amount <= 0.0 || grid.values.is_empty() {
        return;
    }
    let voxels = (amount / grid.frame.cell).min(MOST);
    let passes = (voxels / PASS).powi(2).ceil().max(1.0);
    let reach = voxels / passes.sqrt();
    let before = volume(grid);
    for _ in 0..passes as usize {
        if stopped() {
            return;
        }
        pass(grid, reach as f32, stopped);
    }
    keep_volume(grid, before);
}

/// The place of each brick with values in the grid of bricks.
fn places(grid: &Sparse) -> Vec<[usize; 3]> {
    let dims = brick_dims(&grid.frame);
    let mut out = vec![[0; 3]; grid.values.len() / BRICK_CELLS];
    for (b, own) in grid.bricks.iter().enumerate() {
        if *own != INSIDE && *own != OUTSIDE {
            out[*own as usize] = [b % dims[0], b / dims[0] % dims[1], b / (dims[0] * dims[1])];
        }
    }
    out
}

/// A number for every voxel of a brick and `SIDE` around it, from `value`,
/// which takes whole-grid places.
fn around(grid: &Sparse, brick: [usize; 3]) -> Vec<f32> {
    let dims = brick_dims(&grid.frame).map(|n| n * BRICK);
    let mut out = Vec::with_capacity(WIDE * WIDE * WIDE);
    let at = |a: usize, n: usize| (brick[a] * BRICK + n).saturating_sub(SIDE).min(dims[a] - 1);
    for z in 0..WIDE {
        for y in 0..WIDE {
            for x in 0..WIDE {
                out.push(grid.value([at(0, x), at(1, y), at(2, z)]));
            }
        }
    }
    out
}

fn wide(x: usize, y: usize, z: usize) -> usize {
    x + WIDE * (y + WIDE * z)
}

/// The directions in which the distances grow, in the block of [`around`];
/// zero where a distance is cut at the band.
fn directions(d: &[f32], band: f32) -> Vec<Vec3> {
    let mut out = vec![Vec3::ZERO; d.len()];
    let known = |i: usize| d[i].abs() < band;
    let steps = [1, WIDE, WIDE * WIDE];
    for (i, n) in out.iter_mut().enumerate() {
        if !known(i) {
            continue;
        }
        let own = [i % WIDE, i / WIDE % WIDE, i / (WIDE * WIDE)];
        let mut slope = [0f32; 3];
        for a in 0..3 {
            let low = if own[a] > 0 { i - steps[a] } else { i };
            let high = if own[a] + 1 < WIDE { i + steps[a] } else { i };
            let low = if known(low) { low } else { i };
            let high = if known(high) { high } else { i };
            if high > low {
                slope[a] = (d[high] - d[low]) / ((high - low) / steps[a]) as f32;
            }
        }
        *n = Vec3::from_array(slope).normalize_or_zero();
    }
    out
}

fn pass(grid: &mut Sparse, reach: f32, stopped: &(dyn Fn() -> bool + Sync)) {
    let places = places(grid);
    let (cell, band) = (grid.frame.cell as f32, grid.band);
    let span = 2 * SIDE + 1;
    let middle = SIDE as f32;
    let offsets: Vec<(usize, Vec3, f32)> = (0..span * span * span)
        .map(|n| {
            let (x, y, z) = (n % span, n / span % span, n / (span * span));
            let to = Vec3::new(x as f32, y as f32, z as f32) - Vec3::splat(middle);
            let weight =
                (-0.5 * to.length_squared() / (reach * reach).max(f32::MIN_POSITIVE)).exp();
            (wide(x, y, z), to * cell, weight)
        })
        .collect();
    let from: &Sparse = grid;
    let made = threads::map(places.len(), |b| {
        if stopped() {
            return Vec::new();
        }
        let d = around(from, places[b]);
        let n = directions(&d, band);
        let mut out = Vec::with_capacity(BRICK_CELLS);
        for c in 0..BRICK_CELLS {
            // The first of the voxels looked at.
            let corner = wide(c % BRICK, c / BRICK % BRICK, c / (BRICK * BRICK));
            let own = corner + wide(SIDE, SIDE, SIDE);
            let (value, up) = (d[own], n[own]);
            if value.abs() >= band || up == Vec3::ZERO {
                out.push(value);
                continue;
            }
            let (mut sum, mut all) = (0.0, 0.0);
            for (step, to, weight) in &offsets {
                let q = corner + step;
                if d[q].abs() >= band {
                    continue;
                }
                let alike = up.dot(n[q]) - SAME_FACE;
                if alike <= 0.0 {
                    continue;
                }
                let w = weight * alike;
                sum += w * (d[q] - 0.5 * (up + n[q]).dot(*to));
                all += w;
            }
            let new = if all > 0.0 { sum / all } else { value };
            out.push(new.clamp(-band, band));
        }
        out
    });
    // All bricks of a pass, or none.
    if made.iter().all(|b| b.len() == BRICK_CELLS) {
        grid.values = made.concat();
    }
}

/// The part of a voxel that is inside, from the distance of its middle.
fn share(d: f64, cell: f64) -> f64 {
    (0.5 - d / cell).clamp(0.0, 1.0)
}

/// The volume of the bricks with values, in voxels.
fn volume(grid: &Sparse) -> f64 {
    let cell = grid.frame.cell;
    threads::sum(grid.values.len(), |r| {
        grid.values[r]
            .iter()
            .map(|v| share(f64::from(*v), cell))
            .sum()
    })
}

/// Moves the surface as a whole until the volume is `before` again.
fn keep_volume(grid: &mut Sparse, before: f64) {
    let (cell, band) = (grid.frame.cell, grid.band);
    for _ in 0..3 {
        let near = |v: &&f32| f64::from(v.abs()) < 0.5 * cell;
        // Voxels within half a cell: the area times one, in voxels.
        let area = grid.values.iter().filter(near).count() as f64;
        if area == 0.0 {
            return;
        }
        let step = (volume(grid) - before) / area * cell;
        let step = step.clamp(-0.5 * cell, 0.5 * cell) as f32;
        for v in grid.values.iter_mut().filter(|v| v.abs() < band) {
            *v = (*v + step).clamp(-band, band);
        }
    }
}
