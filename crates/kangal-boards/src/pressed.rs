// SPDX-License-Identifier: AGPL-3.0-or-later
//! A board that is pressed (docs/design/boards.md, "Bending"): by the needles
//! of a test bed, by plugging in, by a finger. The plate of `plate.rs`, at
//! rest.

use crate::board::{Grid, Rect};
use crate::error::{bad, BoardError};
use crate::plate::{corners_of, unknowns, Hold, Plate};

/// A force on a small patch of the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    pub middle: [f64; 2],
    /// Of the side of the square it presses on, mm.
    pub size: f64,
    /// N, into the top; below 0 from the bottom upwards.
    pub force: f64,
}

/// The shape of a pressed board.
#[derive(Clone, Debug)]
pub struct Bent {
    grid: Grid,
    corners: Vec<Option<usize>>,
    /// The height, and the slopes and the twist times the step.
    vector: Vec<f64>,
    thickness: f64,
}

/// Integrals of the four cubics from 0 to `s` of a length of 1.
fn sums(s: f64) -> [f64; 4] {
    let [a, b, c] = [s * s, s.powi(3), s.powi(4)];
    [
        s - b + 0.5 * c,
        0.5 * a - 2.0 / 3.0 * b + 0.25 * c,
        b - 0.5 * c,
        0.25 * c - b / 3.0,
    ]
}

/// The cubics at `s` of a length of `h`, and their first and second
/// derivatives.
fn cubics(s: f64, h: f64) -> [[f64; 4]; 3] {
    let [a, b] = [s * s, s.powi(3)];
    let first = [
        6.0 * (a - s),
        1.0 - 4.0 * s + 3.0 * a,
        6.0 * (s - a),
        3.0 * a - 2.0 * s,
    ];
    let second = [12.0 * s - 6.0, 6.0 * s - 4.0, 6.0 - 12.0 * s, 6.0 * s - 2.0];
    [
        [
            1.0 - 3.0 * a + 2.0 * b,
            s - 2.0 * a + b,
            3.0 * a - 2.0 * b,
            b - a,
        ],
        first.map(|v| v / h),
        second.map(|v| v / (h * h)),
    ]
}

/// The part of a cell from `low` to `high`, 0 to 1 along each axis; empty
/// where they do not meet.
fn covered(grid: &Grid, cell: usize, p: &Press) -> [[f64; 2]; 2] {
    let at = grid.cell(cell);
    [0, 1].map(|k| {
        let first = grid.origin[k] + at[k] as f64 * grid.step[k];
        let ends = [-0.5, 0.5].map(|half| p.middle[k] + half * p.size);
        ends.map(|e| ((e - first) / grid.step[k]).clamp(0.0, 1.0))
    })
}

impl Plate {
    /// The board held at `holds` under `presses`.
    pub fn pressed(
        &self,
        holds: &[Hold],
        presses: &[Press],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Bent, BoardError> {
        let system = self.system(holds, stopped)?;
        let grid = &self.grid;
        let mut all = vec![0.0; system.free.len()];
        for p in presses {
            let real = p.force.is_finite() && p.middle.iter().all(|m| m.is_finite());
            if !(real && p.size > 0.0 && p.size.is_finite()) {
                return Err(bad("a force on the board or the size of its patch"));
            }
            let own: Vec<_> = grid
                .cells()
                .map(|n| (n, covered(grid, n, p)))
                .filter(|(_, c)| c.iter().all(|[a, b]| b > a))
                .collect();
            let part = |c: &[[f64; 2]; 2]| (c[0][1] - c[0][0]) * (c[1][1] - c[1][0]);
            let on: f64 = own.iter().map(|(_, c)| part(c)).sum::<f64>() * grid.area();
            // Half beside the board is a mistake, not a force on its edge.
            if on < 0.5 * p.size * p.size {
                let [x, y] = p.middle;
                return Err(bad(format!(
                    "the force at {x:.2}, {y:.2} mm does not press on the board"
                )));
            }
            let pressure = p.force / on;
            for (n, c) in own {
                let [x, y] = c.map(|[a, b]| {
                    let [a, b] = [sums(a), sums(b)];
                    [0, 1, 2, 3].map(|i| b[i] - a[i])
                });
                let at = corners_of(grid, n).map(|c| system.corners[c].unwrap_or_default());
                for (c, i, p, q) in unknowns() {
                    // Into the top is down.
                    all[at[c] + i] -= pressure * grid.area() * x[p] * y[q];
                }
            }
        }
        let count = system.free.iter().flatten().count();
        let mut right = vec![0.0; count];
        for (own, f) in all.iter().zip(&system.free) {
            if let Some(f) = f {
                right[*f] = *own;
            }
        }
        let found = system.stiffness.solve(&right)?;
        if !found.iter().all(|v| v.is_finite()) {
            return Err(BoardError::Free);
        }
        Ok(Bent {
            vector: system.whole(&found),
            corners: system.corners,
            grid: grid.clone(),
            thickness: self.thickness,
        })
    }
}

impl Bent {
    /// The height at the corners of the cells, mm, `None` off the board.
    pub fn corners(&self) -> Vec<Option<f64>> {
        let own = |c: &Option<usize>| c.map(|c| self.vector[c]);
        self.corners.iter().map(own).collect()
    }

    /// The largest strain of the skin at `s` (0 to 1 along each axis) of a
    /// cell, on whichever side it pulls.
    fn strain_in(&self, cell: usize, s: [f64; 2]) -> f64 {
        let at = corners_of(&self.grid, cell).map(|c| self.corners[c].unwrap_or_default());
        let [x, y] = [0, 1].map(|k| cubics(s[k], self.grid.step[k]));
        let sum = |a: &[f64; 4], b: &[f64; 4]| -> f64 {
            let own =
                |(c, i, p, q): (usize, usize, usize, usize)| self.vector[at[c] + i] * a[p] * b[q];
            unknowns().map(own).sum()
        };
        let along = sum(&x[2], &y[0]);
        let across = sum(&x[0], &y[2]);
        let twist = sum(&x[1], &y[1]);
        // The larger of the two bends of the surface, whichever way it goes.
        let middle = 0.5 * (along + across);
        let radius = (0.5 * (along - across)).hypot(twist);
        0.5 * self.thickness * (middle.abs() + radius)
    }

    /// The same at the point `p`; off the board, at the nearest cell.
    pub fn strain(&self, p: [f64; 2]) -> f64 {
        let off = |n: &usize| {
            let m = self.grid.middle(self.grid.cell(*n));
            let away = |k: usize| ((p[k] - m[k]).abs() - 0.5 * self.grid.step[k]).max(0.0);
            away(0).hypot(away(1))
        };
        let near = (self.grid.cells()).min_by(|a, b| off(a).total_cmp(&off(b)));
        near.map_or(0.0, |n| {
            let at = self.grid.cell(n);
            let own = [0, 1].map(|k| {
                let first = self.grid.origin[k] + at[k] as f64 * self.grid.step[k];
                ((p[k] - first) / self.grid.step[k]).clamp(0.0, 1.0)
            });
            self.strain_in(n, own)
        })
    }

    /// The largest strain at the corners of a part, where its joints break
    /// first.
    pub fn strain_at(&self, part: &Rect) -> f64 {
        let all = part.corners().map(|p| self.strain(p));
        kangal_field::largest(all)
    }

    /// The strain in the middle of each cell of the grid.
    pub fn strains(&self) -> Vec<f64> {
        let cells = 0..self.grid.inside.len();
        cells
            .map(|n| match self.grid.inside[n] {
                true => self.strain_in(n, [0.5, 0.5]),
                false => 0.0,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cubics_are_those_of_the_plate() {
        let [own, ..] = cubics(0.5, 2.0);
        assert_eq!(own, [0.5, 0.125, 0.5, -0.125]);
        // Whole: a half, a twelfth, a half, minus a twelfth.
        let whole = sums(1.0);
        for (got, want) in whole.iter().zip([0.5, 1.0 / 12.0, 0.5, -1.0 / 12.0]) {
            assert!((got - want).abs() < 1e-12, "{got} for {want}");
        }
        // The sum of a short piece is its value times its length.
        let [a, b] = [sums(0.3), sums(0.300_001)];
        let at = cubics(0.300_000_5, 1.0)[0];
        for i in 0..4 {
            assert!(((b[i] - a[i]) / 1e-6 - at[i]).abs() < 1e-6);
        }
        let bend = cubics(0.5, 2.0)[2];
        assert_eq!(bend, [0.0, -0.25, 0.0, 0.25]);
    }
}
