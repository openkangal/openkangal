// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shape functions of bricks with 8 nodes, and what their 12 middle nodes add
//! (the serendipity family).

use super::{Functions, Local};
use crate::ElementType;

pub(super) const CORNERS: [Local; 8] = [
    [-1.0, -1.0, -1.0],
    [1.0, -1.0, -1.0],
    [1.0, 1.0, -1.0],
    [-1.0, 1.0, -1.0],
    [-1.0, -1.0, 1.0],
    [1.0, -1.0, 1.0],
    [1.0, 1.0, 1.0],
    [-1.0, 1.0, 1.0],
];

/// The product of three values each of one coordinate, given with their
/// slopes, and its slopes.
fn product(f: [[f64; 2]; 3]) -> (f64, [f64; 3]) {
    let [[a, da], [b, db], [c, dc]] = f;
    (a * b * c, [da * b * c, a * db * c, a * b * dc])
}

/// Falls evenly from 1 at `corner` (-1 or 1) to 0 at the other end.
fn towards(corner: f64, at: f64) -> [f64; 2] {
    [0.5 * (1.0 + corner * at), 0.5 * corner]
}

pub(super) fn linear(p: Local) -> Functions {
    let mut out = Functions::NONE;
    for (node, c) in CORNERS.iter().enumerate() {
        let (n, slope) = product(std::array::from_fn(|k| towards(c[k], p[k])));
        out.set(node, n, slope);
    }
    out
}

pub(super) fn middles(p: Local, out: &mut Functions) {
    for (k, &(a, b)) in ElementType::Hex20.edges().iter().enumerate() {
        let (from, to) = (CORNERS[a], CORNERS[b]);
        let (n, slope) = product(std::array::from_fn(|i| {
            if from[i] == to[i] {
                towards(from[i], p[i])
            } else {
                [1.0 - p[i] * p[i], -2.0 * p[i]]
            }
        }));
        out.set(8 + k, n, slope);
    }
}
