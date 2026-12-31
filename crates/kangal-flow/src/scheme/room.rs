// SPDX-License-Identifier: AGPL-3.0-or-later
//! Between which values the neighbours of a cell lie. A value carried from a
//! cell to a face stays within them: cells cut by a wall have few neighbours, all
//! on one side, and a gradient from these may say anything.

use super::Cells;

/// For each cell the least and the largest value of itself and its neighbours.
/// `at`: the values on the boundary, where they count.
pub(super) fn room(cells: &Cells, v: &[f64], at: impl Fn(usize) -> Option<f64>) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = v.iter().map(|v| (*v, *v)).collect();
    let mut meets = |c: usize, v: f64| out[c] = (out[c].0.min(v), out[c].1.max(v));
    for f in &cells.faces {
        meets(f.from as usize, v[f.to as usize]);
        meets(f.to as usize, v[f.from as usize]);
    }
    for (i, b) in cells.bounds.iter().enumerate() {
        if let Some(v) = at(i) {
            meets(b.cell as usize, v);
        }
    }
    out
}
