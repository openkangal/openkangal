// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shape functions of wedges with 6 nodes, and what their 9 middle nodes add.

use super::{Functions, Local};

pub(super) const CORNERS: [Local; 6] = [
    [0.0, 0.0, -1.0],
    [1.0, 0.0, -1.0],
    [0.0, 1.0, -1.0],
    [0.0, 0.0, 1.0],
    [1.0, 0.0, 1.0],
    [0.0, 1.0, 1.0],
];

/// The slopes along `r` and `s` of the three coordinates of the triangle.
const SLOPES: [[f64; 2]; 3] = [[-1.0, -1.0], [1.0, 0.0], [0.0, 1.0]];

fn triangle(p: Local) -> [f64; 3] {
    [1.0 - p[0] - p[1], p[0], p[1]]
}

/// The lower triangle, then the upper one: their part at `t` and its slope.
fn halves(t: f64) -> [[f64; 2]; 2] {
    [[0.5 * (1.0 - t), -0.5], [0.5 * (1.0 + t), 0.5]]
}

pub(super) fn linear(p: Local) -> Functions {
    let mut out = Functions::NONE;
    let l = triangle(p);
    for (level, [h, dh]) in halves(p[2]).into_iter().enumerate() {
        for i in 0..3 {
            let [dr, ds] = SLOPES[i];
            out.set(3 * level + i, l[i] * h, [dr * h, ds * h, l[i] * dh]);
        }
    }
    out
}

pub(super) fn middles(p: Local, out: &mut Functions) {
    let (l, t) = (triangle(p), p[2]);
    for (level, [h, dh]) in halves(t).into_iter().enumerate() {
        for i in 0..3 {
            let j = (i + 1) % 3;
            let slope = |k: usize| 4.0 * (SLOPES[i][k] * l[j] + l[i] * SLOPES[j][k]);
            let both = 4.0 * l[i] * l[j];
            out.set(
                6 + 3 * level + i,
                both * h,
                [slope(0) * h, slope(1) * h, both * dh],
            );
        }
    }
    let bow = 1.0 - t * t;
    for i in 0..3 {
        let [dr, ds] = SLOPES[i];
        out.set(12 + i, l[i] * bow, [dr * bow, ds * bow, -2.0 * t * l[i]]);
    }
}
