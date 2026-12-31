// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plain surfaces of triangles: a ball to show the sound on around a part, a
//! round disc, and points on a ring for the pattern of the directions.
//! Design: `docs/design/sound.md`, "Directions".

use super::Piece;
use kangal_field::vec3::{add, cross, norm, sub, V3};
use std::collections::HashMap;
use std::f64::consts::TAU;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub points: Vec<V3>,
    pub triangles: Vec<[u32; 3]>,
}

impl Surface {
    /// Triangles without an area are left out.
    pub fn pieces(&self) -> impl Iterator<Item = Piece> + '_ {
        self.triangles
            .iter()
            .filter_map(|t| Piece::of(t.map(|i| self.points[i as usize])))
    }
}

/// A ball with its triangles facing outwards: an icosahedron whose triangles
/// are cut in four `times` times.
pub fn ball(centre: V3, radius: f64, times: usize) -> Surface {
    let g = 0.5 * (1.0 + 5f64.sqrt());
    let mut points: Vec<V3> = Vec::new();
    for (a, b) in [(1.0, g), (-1.0, g), (1.0, -g), (-1.0, -g)] {
        points.extend([[0.0, a, b], [a, b, 0.0], [b, 0.0, a]]);
    }
    // Neighbours are 2 apart; three that are neighbours make a triangle.
    let near = |i: usize, j: usize| (norm(sub(points[i], points[j])) - 2.0).abs() < 1e-9;
    let mut triangles = Vec::new();
    for i in 0..12 {
        for j in i + 1..12 {
            for k in j + 1..12 {
                if near(i, j) && near(j, k) && near(i, k) {
                    let (a, b, c) = (points[i], points[j], points[k]);
                    let n = cross(sub(b, a), sub(c, a));
                    let out = n[0] * a[0] + n[1] * a[1] + n[2] * a[2] > 0.0;
                    let (j, k) = if out { (j, k) } else { (k, j) };
                    triangles.push([i as u32, j as u32, k as u32]);
                }
            }
        }
    }
    for _ in 0..times {
        let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
        let mut finer = Vec::with_capacity(4 * triangles.len());
        for [a, b, c] in triangles {
            let mut middle = |a: u32, b: u32| {
                *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let mut m = points[a as usize];
                    add(&mut m, 1.0, points[b as usize]);
                    // All of one length again.
                    let long = norm(m);
                    points.push(m.map(|v| v * norm(points[0]) / long));
                    points.len() as u32 - 1
                })
            };
            let (d, e, f) = (middle(a, b), middle(b, c), middle(c, a));
            finer.extend([[a, d, f], [d, b, e], [f, e, c], [d, e, f]]);
        }
        triangles = finer;
    }
    let scale = radius / norm(points[0]);
    let place = |p: &V3| [0, 1, 2].map(|k| centre[k] + scale * p[k]);
    Surface {
        points: points.iter().map(place).collect(),
        triangles,
    }
}

/// A round disc in the plane z = 0 around the origin, facing up, of `rings`
/// rings of triangles, with the area of the circle.
pub fn disc(radius: f64, rings: usize) -> Surface {
    let mut out = Surface {
        points: vec![[0.0; 3]],
        triangles: Vec::new(),
    };
    // Ring `r` has 6r points and begins at 1 + 3r(r-1).
    let first = |r: usize| if r == 0 { 0 } else { 1 + 3 * r * (r - 1) };
    let edge = TAU / (6 * rings) as f64;
    let wider = (edge / edge.sin()).sqrt();
    for r in 1..=rings {
        let far = wider * radius * r as f64 / rings as f64;
        for i in 0..6 * r {
            let t = TAU * i as f64 / (6 * r) as f64;
            out.points.push([far * t.cos(), far * t.sin(), 0.0]);
        }
        for sixth in 0..6 {
            let outer = |i: usize| (first(r) + (sixth * r + i) % (6 * r)) as u32;
            let inner = |i: usize| match r {
                1 => 0,
                _ => (first(r - 1) + (sixth * (r - 1) + i) % (6 * (r - 1))) as u32,
            };
            for i in 0..r {
                out.triangles.push([inner(i), outer(i), outer(i + 1)]);
                if i + 1 < r {
                    out.triangles.push([inner(i), outer(i + 1), inner(i + 1)]);
                }
            }
        }
    }
    out
}

/// `count` directions of length one around `axis`, from `start` on, which is
/// taken at right angles to it. `None` when both are parallel.
pub fn ring(axis: V3, start: V3, count: usize) -> Option<Vec<V3>> {
    let side = cross(axis, start);
    let first = cross(side, axis);
    let (a, b) = (norm(first), norm(side));
    if !(a > 1e-12 && b > 1e-12) {
        return None;
    }
    let at = |i: usize| {
        let (sin, cos) = (TAU * i as f64 / count as f64).sin_cos();
        [0, 1, 2].map(|k| cos * first[k] / a + sin * side[k] / b)
    };
    Some((0..count).map(at).collect())
}

#[cfg(test)]
#[path = "ball_tests.rs"]
mod tests;
