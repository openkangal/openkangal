// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nearest point on a flat triangle and on a curved six-node triangle.
//! See docs/design/field-exchange.md.

use crate::shape::length;
use crate::{cross, dot, sub};

/// Barycentric coordinates of the point of triangle `t` nearest to `p`.
pub(crate) fn on_triangle(p: [f64; 3], t: &[[f64; 3]; 3]) -> [f64; 3] {
    let normal = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    let area2 = dot(normal, normal);
    if area2 > 0.0 {
        // Signed areas of the three parts seen along the normal.
        let part = |a: usize, b: usize| dot(normal, cross(sub(t[a], p), sub(t[b], p))) / area2;
        let l = [part(1, 2), part(2, 0), part(0, 1)];
        if l.iter().all(|v| *v >= 0.0) {
            let s = l[0] + l[1] + l[2];
            return l.map(|v| v / s);
        }
    }
    // Outside the triangle's prism the nearest point is on an edge.
    let mut best = ([1.0, 0.0, 0.0], f64::INFINITY);
    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
        let d = sub(t[b], t[a]);
        let len2 = dot(d, d);
        let s = if len2 > 0.0 {
            (dot(sub(p, t[a]), d) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut l = [0.0; 3];
        l[a] = 1.0 - s;
        l[b] = s;
        let dist = length(sub(p, combine(&l, t)));
        if dist < best.1 {
            best = (l, dist);
        }
    }
    best.0
}

fn combine(l: &[f64; 3], t: &[[f64; 3]; 3]) -> [f64; 3] {
    std::array::from_fn(|k| l[0] * t[0][k] + l[1] * t[1][k] + l[2] * t[2][k])
}

/// A triangle with corners `c` and middle nodes `m` on its edges 01, 12, 20.
#[derive(Clone, Copy)]
pub(crate) struct CurvedTriangle {
    pub c: [[f64; 3]; 3],
    pub m: [[f64; 3]; 3],
}

impl CurvedTriangle {
    pub fn position(&self, l: &[f64; 3]) -> [f64; 3] {
        std::array::from_fn(|k| {
            (0..3)
                .map(|i| {
                    let j = (i + 1) % 3;
                    l[i] * (2.0 * l[i] - 1.0) * self.c[i][k] + 4.0 * l[i] * l[j] * self.m[i][k]
                })
                .sum()
        })
    }

    /// The flat triangle that touches the surface at `l`, with the same
    /// parameters.
    fn tangent_triangle(&self, l: &[f64; 3]) -> [[f64; 3]; 3] {
        // Derivative along each barycentric coordinate; middle node i lies
        // between corners i and i+1.
        let d: [[f64; 3]; 3] = std::array::from_fn(|i| {
            let (next, prev) = ((i + 1) % 3, (i + 2) % 3);
            std::array::from_fn(|k| {
                (4.0 * l[i] - 1.0) * self.c[i][k]
                    + 4.0 * (l[next] * self.m[i][k] + l[prev] * self.m[prev][k])
            })
        });
        let at = self.position(l);
        let slope = combine(l, &d);
        std::array::from_fn(|i| std::array::from_fn(|k| at[k] + d[i][k] - slope[k]))
    }

    /// Barycentric coordinates of the nearest point to `p`: from the nearest
    /// of the four flat parts, steps on the tangent triangle that only ever
    /// come closer.
    pub fn nearest(&self, p: [f64; 3]) -> [f64; 3] {
        const PARTS: [[[f64; 3]; 3]; 4] = [
            [[1.0, 0.0, 0.0], [0.5, 0.5, 0.0], [0.5, 0.0, 0.5]],
            [[0.0, 1.0, 0.0], [0.0, 0.5, 0.5], [0.5, 0.5, 0.0]],
            [[0.0, 0.0, 1.0], [0.5, 0.0, 0.5], [0.0, 0.5, 0.5]],
            [[0.5, 0.5, 0.0], [0.0, 0.5, 0.5], [0.5, 0.0, 0.5]],
        ];
        let away = |l: &[f64; 3]| length(sub(p, self.position(l)));
        let mut best = ([1.0, 0.0, 0.0], f64::INFINITY);
        for part in &PARTS {
            let flat = part.map(|l| self.position(&l));
            let l = combine(&on_triangle(p, &flat), part);
            let d = away(&l);
            if d < best.1 {
                best = (l, d);
            }
        }
        for _ in 0..50 {
            let (l, d) = best;
            let goal = on_triangle(p, &self.tangent_triangle(&l));
            let step = sub(goal, l);
            if step.iter().all(|v| v.abs() <= 1e-14) {
                break;
            }
            let closer = (0..12)
                .map(|h| 0.5f64.powi(h))
                .map(|s| std::array::from_fn(|k| l[k] + s * step[k]))
                .map(|m| (m, away(&m)))
                .find(|m| m.1 < d);
            match closer {
                Some(m) => best = m,
                None => break,
            }
        }
        best.0
    }
}
