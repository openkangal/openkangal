// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shape functions of pyramids with 5 nodes, and what their 8 middle nodes
//! add. They are quotients (Bedrosian 1992), so that every face fits the
//! triangle or the four-sided face of a neighbour; at the top the slopes
//! depend on the direction one comes from, and those along the middle line
//! are given.

use super::{Functions, Local};

pub(super) const CORNERS: [Local; 5] = [
    [-1.0, -1.0, 0.0],
    [1.0, -1.0, 0.0],
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
];

/// Half the width at the height `t`; never quite 0, to divide by. The values
/// themselves take the width as it is: at the top they are 0, not nearly 0.
fn width(t: f64) -> f64 {
    (1.0 - t).max(1e-12)
}

/// `a b / q` with `a = q + c r` and `b = q + d s` for the base corner
/// `(c, d)`, and its slopes along `r`, `s` and `t`.
fn towards(corner: Local, [r, s, t]: Local) -> (f64, [f64; 3]) {
    let q = width(t);
    let (a, b) = (q + corner[0] * r, q + corner[1] * s);
    let slope = [
        corner[0] * b / q,
        corner[1] * a / q,
        a * b / q / q - (a + b) / q,
    ];
    let own = 1.0 - t;
    let value = (own + corner[0] * r) * (own + corner[1] * s) / q;
    (value, slope)
}

pub(super) fn linear(p: Local) -> Functions {
    let mut out = Functions::NONE;
    for (node, c) in CORNERS[..4].iter().enumerate() {
        let (value, slope) = towards(*c, p);
        out.set(node, 0.25 * value, slope.map(|d| 0.25 * d));
    }
    out.set(4, p[2], [0.0, 0.0, 1.0]);
    out
}

pub(super) fn middles(p: Local, out: &mut Functions) {
    let [r, s, t] = p;
    let q = width(t);
    // The edges of the base: along one coordinate, at one end of the other.
    for (k, end) in [-1.0, 1.0, 1.0, -1.0].into_iter().enumerate() {
        let along_r = k % 2 == 0;
        let (along, across) = if along_r { (r, s) } else { (s, r) };
        let bow = q * q - along * along;
        let b = q + end * across;
        let value = 0.5 * bow * b / q;
        let by_along = -along * b / q;
        let by_across = 0.5 * bow * end / q;
        let by_t = value / q - b - 0.5 * bow / q;
        let slope = if along_r {
            [by_along, by_across, by_t]
        } else {
            [by_across, by_along, by_t]
        };
        out.set(5 + k, value, slope);
    }
    // The edges to the top.
    for (k, c) in CORNERS[..4].iter().enumerate() {
        let (value, slope) = towards(*c, p);
        out.set(
            9 + k,
            t * value,
            [t * slope[0], t * slope[1], value + t * slope[2]],
        );
    }
}
