// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sides of a free-form face that run along one of its parameters
//! (docs/design/kernel.md §6).
//!
//! The samples of a seam, or of any edge along a parameter line, are projected
//! onto the surface one by one: their parameters across the line differ by the
//! rounding of the search. Three samples in a row then make a triangle without
//! width along the seam wherever the middle one lies a hair outside the other
//! two. Samples within the tolerance of one line are put on it exactly.

use crate::bspline::BsplineSurface;
use crate::tol;
use glam::{DVec2, DVec3};

/// Puts every run of points of `ring` that keeps one parameter within the
/// tolerance on one parameter line. The points in space stay.
pub(super) fn straighten(b: &BsplineSurface, ring: &mut [(DVec2, DVec3)]) {
    let n = ring.len();
    if n < 3 {
        return;
    }
    let domain = b.domain();
    for dir in 0..2 {
        let most = tol::CLOSE * (domain[dir][1] - domain[dir][0]);
        // How much the parameter may differ from the line at a point.
        let same = |a: DVec2, q: DVec2| {
            let off = (a[dir] - q[dir]).abs();
            off == 0.0 || off <= most && off * b.d1(q)[dir].length() <= tol::LINEAR
        };
        // A run is followed from its start, which may lie before the first
        // point of the ring.
        let Some(start) = (0..n).find(|&i| !same(ring[(i + n - 1) % n].0, ring[i].0)) else {
            continue;
        };
        let mut line = ring[start].0;
        for k in 1..n {
            let q = &mut ring[(start + k) % n].0;
            if same(line, *q) {
                q[dir] = line[dir];
            } else {
                line = *q;
            }
        }
    }
}
