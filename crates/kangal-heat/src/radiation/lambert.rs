// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of its view a small flat piece gives to a triangle: Lambert's
//! sum over the edges, exact for any place and any triangle.

use crate::vec3::{cross, dot, norm, sub, V3};
use std::f64::consts::PI;

pub(crate) type Triangle = [V3; 3];

/// Twice the area along the normal.
pub(crate) fn across(t: &Triangle) -> V3 {
    cross(sub(t[1], t[0]), sub(t[2], t[0]))
}

/// The part (0 to 1) of what leaves a point `x` with the normal `n` that
/// reaches the front of `t`, with nothing in between.
pub(crate) fn seen(x: V3, n: V3, t: &Triangle) -> f64 {
    let from = t.map(|p| sub(p, x));
    if dot(across(t), from[0]) >= 0.0 {
        return 0.0;
    }
    // Only what is above the plane of the point counts.
    let above = from.map(|p| dot(n, p));
    let mut shape = [[0.0; 3]; 4];
    let mut count = 0;
    for i in 0..3 {
        let j = (i + 1) % 3;
        if above[i] > 0.0 {
            shape[count] = from[i];
            count += 1;
        }
        if (above[i] > 0.0) != (above[j] > 0.0) {
            let s = above[i] / (above[i] - above[j]);
            shape[count] = [0, 1, 2].map(|k| from[i][k] + s * (from[j][k] - from[i][k]));
            count += 1;
        }
    }
    let mut sum = 0.0;
    for i in 0..count {
        let (a, b) = (shape[i], shape[(i + 1) % count]);
        let c = cross(a, b);
        let size = norm(c);
        if size > 0.0 {
            sum += size.atan2(dot(a, b)) * dot(n, c) / size;
        }
    }
    (sum.abs() / (2.0 * PI)).min(1.0)
}
