// SPDX-License-Identifier: AGPL-3.0-or-later
//! Printed without supports: a voxel can only be as dense as the densest of
//! the five under it (Langelaar, "An additive manufacturing filter for
//! topology optimization of print-ready designs", 2017). With cubes that is
//! an overhang of 45 degrees.

use super::draw::Columns;
use crate::problem::{Cell, Direction};

/// The smooth largest of five: the root of a sum of powers. It is never less
/// than the largest: anything lost would be lost again in every layer, and a
/// slender strut would fade on its way up. It is at most 4 per cent more.
const POWER: f64 = 40.0;
/// Rounds off the smaller of two. Over nothing it leaves half the root of
/// this in every layer.
const ROUND: f64 = 1e-6;

pub(crate) struct Print {
    columns: Columns,
    /// The first layer with any voxel of the space.
    plate: usize,
    /// Voxels that are there whatever is under them.
    kept: Vec<bool>,
}

/// The smaller of two, rounded, and its slopes.
fn smaller(a: f64, b: f64) -> (f64, f64, f64) {
    let away = ((a - b) * (a - b) + ROUND).sqrt();
    let value = 0.5 * (a + b - away + ROUND.sqrt());
    let turn = (a - b) / away;
    (value, 0.5 * (1.0 - turn), 0.5 * (1.0 + turn))
}

impl Print {
    pub fn new(dims: [usize; 3], cells: &[Cell], up: Direction) -> Print {
        let columns = Columns::new(dims, up);
        let used = |l: usize| (0..columns.across()).any(|n| cells[columns.at(l, n)] != Cell::Empty);
        let plate = (0..columns.layers()).find(|l| used(*l)).unwrap_or(0);
        Print {
            columns,
            plate,
            kept: cells.iter().map(|c| *c == Cell::Kept).collect(),
        }
    }

    /// The place in a layer of the voxels that carry number `n`.
    fn under(&self, n: usize) -> impl Iterator<Item = usize> {
        let [wide, deep] = self.columns.size();
        let (a, b) = (n % wide, n / wide);
        [
            Some(n),
            (a > 0).then(|| n - 1),
            (a + 1 < wide).then(|| n + 1),
            (b > 0).then(|| n - wide),
            (b + 1 < deep).then(|| n + wide),
        ]
        .into_iter()
        .flatten()
    }

    /// The powers of the densities of a layer.
    fn powers(&self, density: &[f32], layer: usize) -> Vec<f64> {
        (0..self.columns.across())
            .map(|n| f64::from(density[self.columns.at(layer, n)]).powf(POWER))
            .collect()
    }

    /// What can be printed of `wanted`.
    pub fn printed(&self, wanted: &[f32]) -> Vec<f32> {
        let mut out = wanted.to_vec();
        for l in self.plate + 1..self.columns.layers() {
            let below = self.powers(&out, l - 1);
            for n in 0..self.columns.across() {
                let e = self.columns.at(l, n);
                if !self.kept[e] {
                    let sum: f64 = self.under(n).map(|m| below[m]).sum();
                    let least = smaller(f64::from(wanted[e]), sum.powf(1.0 / POWER)).0;
                    out[e] = least.clamp(0.0, 1.0) as f32;
                }
            }
        }
        out
    }

    pub fn back(&self, wanted: &[f32], printed: &[f32], mut slope: Vec<f32>) -> Vec<f32> {
        for l in (self.plate + 1..self.columns.layers()).rev() {
            let below = self.powers(printed, l - 1);
            for n in 0..self.columns.across() {
                let e = self.columns.at(l, n);
                let s = f64::from(slope[e]);
                if s == 0.0 || self.kept[e] {
                    slope[e] = 0.0;
                    continue;
                }
                let sum: f64 = self.under(n).map(|m| below[m]).sum();
                let root = sum.powf(1.0 / POWER);
                let (_, by_own, by_under) = smaller(f64::from(wanted[e]), root);
                slope[e] = (s * by_own) as f32;
                if sum <= 0.0 {
                    continue;
                }
                for m in self.under(n) {
                    let e = self.columns.at(l - 1, m);
                    let d = f64::from(printed[e]);
                    if d > 0.0 {
                        // The slope of the root of the sum, as a power of a ratio
                        // that is at most 1. With the sum itself to a negative power,
                        // voxels fainter than 1e-8 made it infinite, and in one
                        // round the numbers of the whole part were lost.
                        slope[e] += (s * by_under * (d / root).powf(POWER - 1.0)) as f32;
                    }
                }
            }
        }
        slope
    }
}
