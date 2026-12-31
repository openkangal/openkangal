// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a flow is carried without eating its eddies (docs/design/flow-large-eddies.md).
//!
//! The plain half of two cells, whatever their sizes, neither makes nor loses energy of motion
//! wherever mass balances (Mahesh, Constantinescu and Moin 2004). By itself it is quiet on even
//! cells only, so a small part of what is carried comes from upstream, and all of it where the
//! cells are cut, at openings, and before an outlet, where eddies have to leave.

use super::edges::{Edges, Meets};
use crate::scheme::Cells;
use crate::Place;
use glam::DVec3;
use std::collections::BTreeMap;

/// The part from upstream where eddies are followed, away from the places that want all of it.
/// No source gives it: enough against waves of two cells, little beside what the small eddies
/// take.
pub(super) const USUAL: f64 = 0.05;
/// Of the length of the room before an outlet.
const BEFORE_OUTLET: f64 = 0.1;
/// A face as far behind a wall as this, as a cosine, and as large but for this part, says that
/// the cell between is not cut by the wall.
const SQUARE: f64 = 0.99;
const AS_LARGE: f64 = 0.2;

/// For each face between cells the part of its value that is taken from upstream: `part`, or 1
/// where the cells want it.
pub(super) fn parts(cells: &Cells, edges: &Edges, part: f64) -> Vec<f64> {
    let mut whole = cells.crooked.clone();
    for (i, c, _) in cells.outer() {
        whole[c] |= edges.meets[i].is_opening() || (edges.meets[i].is_wall() && is_cut(cells, i));
    }
    for (middle, out) in outlets(cells, edges) {
        let along = |p: &DVec3| (middle - *p).dot(out);
        let deep = cells
            .centre
            .iter()
            .map(along)
            .fold(0.0, kangal_field::larger);
        for (whole, p) in whole.iter_mut().zip(cells.centre) {
            *whole |= along(p) < BEFORE_OUTLET * deep;
        }
    }
    (cells.inner())
        .map(|(_, a, b, _)| if whole[a] || whole[b] { 1.0 } else { part })
        .collect()
}

/// Has the cell at piece `i` of a wall no face opposite to it?
fn is_cut(cells: &Cells, i: usize) -> bool {
    let (shape, c) = (&cells.bound[i], cells.bounds[i].cell as usize);
    let mut faces = cells.skin.faces(c).map(|(k, second)| {
        let area = cells.faces[k].area;
        if second {
            -area
        } else {
            area
        }
    });
    !faces.any(|area| {
        let size = area.length();
        -area.dot(shape.unit) > SQUARE * size && (size / shape.size - 1.0).abs() < AS_LARGE
    })
}

/// The middle of each place where fluid leaves, and the way out there.
fn outlets(cells: &Cells, edges: &Edges) -> Vec<(DVec3, DVec3)> {
    let mut sums: BTreeMap<Place, (DVec3, DVec3, f64)> = BTreeMap::new();
    for (i, c, s) in cells.outer() {
        let b = &cells.bounds[i];
        let leaves = match edges.meets[i] {
            Meets::Velocity(v) => v.dot(b.area) > 0.0,
            m => m.is_free(),
        };
        if leaves {
            let sum = sums.entry(b.place).or_default();
            sum.0 += (cells.centre[c] + b.offset) * s.size;
            sum.1 += b.area;
            sum.2 += s.size;
        }
    }
    (sums.into_values())
        .map(|(middle, area, size)| (middle / size, area.normalize_or_zero()))
        .collect()
}
