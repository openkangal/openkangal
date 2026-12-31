// SPDX-License-Identifier: AGPL-3.0-or-later
//! The gradient gone through backwards: how a number that is made of gradients changes
//! with the values they were taken from, and with the places of the cells.

use super::gradient::Gradient;
use super::Cells;
use crate::parallel;
use glam::{DMat3, DVec3};

const WORK: usize = 60;

/// How a number changes with the way between the centres at each face, and with the
/// way to each piece of the boundary.
pub(crate) struct Ways {
    pub faces: Vec<DVec3>,
    pub bounds: Vec<DVec3>,
}

impl Ways {
    pub fn none(cells: &Cells) -> Ways {
        Ways {
            faces: vec![DVec3::ZERO; cells.faces.len()],
            bounds: vec![DVec3::ZERO; cells.bounds.len()],
        }
    }
}

impl Gradient {
    /// `by`: how the number changes with the gradient in each cell. Adds to `v` and `at`
    /// how it changes with the values in the cells and at the boundary.
    pub fn back(&self, cells: &Cells, by: &[DVec3], v: &mut [f64], at: &mut [f64]) {
        let own = parallel::collect(by.len(), WORK, |i| self.inverse[i].transpose() * by[i]);
        for (f, w) in cells.faces.iter().zip(&self.faces) {
            let c = (own[f.from as usize] + own[f.to as usize]).dot(*w);
            v[f.to as usize] += c;
            v[f.from as usize] -= c;
        }
        for (k, b) in cells.bounds.iter().enumerate() {
            let c = own[b.cell as usize].dot(self.bounds[k]);
            at[k] += c;
            v[b.cell as usize] -= c;
        }
    }

    /// The same for a vector.
    pub fn back_vector(&self, cells: &Cells, by: &[DMat3], v: &mut [DVec3], at: &mut [DVec3]) {
        let own = parallel::collect(by.len(), WORK, |i| by[i] * self.inverse[i].transpose());
        for (f, w) in cells.faces.iter().zip(&self.faces) {
            let c = (own[f.from as usize] + own[f.to as usize]) * *w;
            v[f.to as usize] += c;
            v[f.from as usize] -= c;
        }
        for (k, b) in cells.bounds.iter().enumerate() {
            let c = own[b.cell as usize] * self.bounds[k];
            at[k] += c;
            v[b.cell as usize] -= c;
        }
    }

    /// How the number changes with the places of the cells, the values held: `rise` is the
    /// gradient of the vector `v` in each cell, `by` how the number changes with it.
    pub fn back_ways(
        &self,
        cells: &Cells,
        (v, at, rise): (&[DVec3], &[DVec3], &[DMat3]),
        by: &[DMat3],
        out: &mut Ways,
    ) {
        for (k, f) in cells.faces.iter().enumerate() {
            let (a, b) = (f.from as usize, f.to as usize);
            let more = v[b] - v[a];
            for i in [a, b] {
                let own = by[i] * self.inverse[i].transpose();
                out.faces[k] += moved(f.step(), self.faces[k], more, rise[i], own);
            }
        }
        for (k, b) in cells.bounds.iter().enumerate() {
            let i = b.cell as usize;
            if self.bounds[k] == DVec3::ZERO {
                continue;
            }
            let own = by[i] * self.inverse[i].transpose();
            out.bounds[k] += moved(b.offset, self.bounds[k], at[k] - v[i], rise[i], own);
        }
    }
}

/// One neighbour's share: its value differs by `more`, it stands `step` away and counts
/// `weight`, which is `step` over the third power of its length.
fn moved(step: DVec3, weight: DVec3, more: DVec3, rise: DMat3, own: DMat3) -> DVec3 {
    let far = step.length_squared();
    let cube = far * far.sqrt();
    // The part the gradient does not explain, and what the weight does to it.
    let left = own.transpose() * (more - rise * step);
    left / cube - step * (3.0 * left.dot(step) / (cube * far)) - rise.transpose() * (own * weight)
}
