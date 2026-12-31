// SPDX-License-Identifier: AGPL-3.0-or-later
//! A four-sided face, its edges straight or bent: its box and the point on it
//! nearest to another. See docs/design/field-exchange.md.

use crate::nearest::on_triangle;
use crate::shape::{control_point, length, midpoint, Aabb};
use crate::vec3::{sub, V3};

/// Four corners in turn, and the middles of the edges after each of them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct QuadFace {
    c: [V3; 4],
    m: [V3; 4],
}

const CORNERS: [[f64; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];

impl QuadFace {
    pub fn flat(c: [V3; 4]) -> QuadFace {
        let m = [0, 1, 2, 3].map(|i| midpoint(c[i], c[(i + 1) % 4]));
        QuadFace { c, m }
    }

    pub fn bent(c: [V3; 4], m: [V3; 4]) -> QuadFace {
        QuadFace { c, m }
    }

    /// The shape functions of corners and middles with their slopes.
    fn functions([u, v]: [f64; 2]) -> [[f64; 3]; 8] {
        let mut out = [[0.0; 3]; 8];
        for (i, [a, b]) in CORNERS.into_iter().enumerate() {
            let (p, q) = (1.0 + a * u, 1.0 + b * v);
            let rest = a * u + b * v - 1.0;
            out[i] = [
                0.25 * p * q * rest,
                0.25 * a * q * (rest + p),
                0.25 * b * p * (rest + q),
            ];
        }
        for (i, end) in [-1.0, 1.0, 1.0, -1.0].into_iter().enumerate() {
            out[4 + i] = if i % 2 == 0 {
                let (bow, q) = (1.0 - u * u, 1.0 + end * v);
                [0.5 * bow * q, -u * q, 0.5 * bow * end]
            } else {
                let (bow, p) = (1.0 - v * v, 1.0 + end * u);
                [0.5 * bow * p, 0.5 * bow * end, -v * p]
            };
        }
        out
    }

    /// The place at `at` and its slopes along both coordinates.
    fn all(&self, at: [f64; 2]) -> [V3; 3] {
        let f = QuadFace::functions(at);
        let x = self.c.iter().chain(&self.m);
        let mut out = [[0.0; 3]; 3];
        for (f, x) in f.iter().zip(x) {
            for (o, f) in out.iter_mut().zip(f) {
                (0..3).for_each(|k| o[k] += f * x[k]);
            }
        }
        out
    }

    fn away(&self, p: V3, at: [f64; 2]) -> f64 {
        length(sub(p, self.all(at)[0]))
    }

    /// The face as a patch lies in the hull of its nine control points.
    pub fn bounds(&self) -> Aabb {
        let mut out = Aabb::EMPTY;
        let mut inner = [0.0; 3];
        for i in 0..4 {
            let control = control_point(self.c[i], self.c[(i + 1) % 4], self.m[i]);
            out.add(self.c[i]);
            out.add(control);
            (0..3).for_each(|k| inner[k] += 0.5 * control[k] - 0.25 * self.c[i][k]);
        }
        out.add(inner);
        out
    }

    /// The coordinates of the point nearest to `p`, and its distance: from the
    /// nearest of eight flat parts, steps on the tangent plane that only ever
    /// come closer.
    pub fn nearest(&self, p: V3) -> ([f64; 2], f64) {
        let mut best = ([-1.0; 2], f64::INFINITY);
        for (u, v) in [(-1.0, -1.0), (0.0, -1.0), (-1.0, 0.0), (0.0, 0.0)] {
            let part = CORNERS.map(|[a, b]| [u + 0.5 * (a + 1.0), v + 0.5 * (b + 1.0)]);
            let at = on_two(p, &part.map(|at| self.all(at)[0]), &part);
            let d = self.away(p, at);
            if d < best.1 {
                best = (at, d);
            }
        }
        for _ in 0..50 {
            let (at, d) = best;
            let [here, along, up] = self.all(at);
            let plane = CORNERS.map(|[a, b]| {
                std::array::from_fn(|k| here[k] + (a - at[0]) * along[k] + (b - at[1]) * up[k])
            });
            let goal = on_two(p, &plane, &CORNERS);
            let step = [goal[0] - at[0], goal[1] - at[1]];
            if step.iter().all(|s| s.abs() <= 1e-14) {
                break;
            }
            let closer = (0..12)
                .map(|h| 0.5f64.powi(h))
                .map(|s| [at[0] + s * step[0], at[1] + s * step[1]])
                .map(|m| (m, self.away(p, m)))
                .find(|m| m.1 < d);
            match closer {
                Some(m) => best = m,
                None => break,
            }
        }
        best
    }
}

/// The point nearest to `p` on the two flat triangles between four places, in
/// the coordinates `at` of these.
fn on_two(p: V3, places: &[V3; 4], at: &[[f64; 2]; 4]) -> [f64; 2] {
    let one = |t: [usize; 3]| {
        let flat = t.map(|i| places[i]);
        let l = on_triangle(p, &flat);
        let sum = |k: usize| (0..3).map(|i| l[i] * flat[i][k]).sum::<f64>();
        let own = |k: usize| (0..3).map(|i| l[i] * at[t[i]][k]).sum::<f64>();
        ([own(0), own(1)], length(sub(p, [sum(0), sum(1), sum(2)])))
    };
    let (a, b) = (one([0, 1, 2]), one([0, 2, 3]));
    if a.1 <= b.1 {
        a.0
    } else {
        b.0
    }
}
