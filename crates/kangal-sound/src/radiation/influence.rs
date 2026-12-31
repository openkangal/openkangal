// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a triangle with an even source does at a point: the integrals over it
//! of `G = e^(-jkr) / (4 pi r)` and of its derivatives along the normals of
//! the triangle and of the point. Design: `docs/design/sound.md`, "The
//! integrals".
//!
//! Far away three points of the triangle do. Near it, and on it, the
//! integrals over the triangle are turned into integrals along its edges,
//! which are smooth: over the distance from the foot of the point they can be
//! done by hand, and the one with two derivatives, which is without end on
//! the triangle itself, becomes its finite part by Stokes' theorem:
//! `n x del` of `del G` over the triangle is `del G` around its border.

use super::piece::Piece;
use kangal_field::vec3::{add, cross, dot, norm, sub, V3};
use kangal_linsolve::c64;
use std::f64::consts::PI;

/// Nearer than this many sizes of the triangle the edges are used.
const NEAR: f64 = 3.0;

const J: c64 = c64 { re: 0.0, im: 1.0 };

/// The four integrals. The derivatives: `double` along the normal of the
/// triangle, `adjoint` along that of the point, `hyper` along both.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Influence {
    pub single: c64,
    pub double: c64,
    pub adjoint: c64,
    pub hyper: c64,
}

impl Influence {
    pub fn add(&mut self, factor: f64, other: &Influence) {
        self.single += other.single * factor;
        self.double += other.double * factor;
        self.adjoint += other.adjoint * factor;
        self.hyper += other.hyper * factor;
    }
}

/// Of `piece` at `x` with the normal `n`, for the wave number `k`.
pub(crate) fn influence(piece: &Piece, x: V3, n: V3, k: f64) -> Influence {
    if norm(sub(piece.centre, x)) > NEAR * piece.size {
        far(piece, x, n, k)
    } else {
        near(piece, x, n, k)
    }
}

fn far(piece: &Piece, x: V3, n: V3, k: f64) -> Influence {
    let mut out = Influence::default();
    let both = dot(n, piece.normal);
    for y in piece.points() {
        let d = sub(y, x);
        let r = norm(d);
        let g = c64::from_polar(piece.area / (12.0 * PI * r), -k * r);
        // Changes of the distance along the two normals.
        let (at, own) = (-dot(d, n) / r, dot(d, piece.normal) / r);
        let first = -(J * k + 1.0 / r) * g;
        let second = (c64::new(2.0 / (r * r) - k * k, 2.0 * k / r)) * g;
        out.single += g;
        out.double += first * own;
        out.adjoint += first * at;
        out.hyper += second * (at * own) - first * ((both + at * own) / r);
    }
    out
}

/// Gauss's rule with six points on (-1, 1).
const GAUSS: [(f64, f64); 6] = [
    (-0.932_469_514_203_152, 0.171_324_492_379_170_35),
    (-0.661_209_386_466_264_5, 0.360_761_573_048_138_6),
    (-0.238_619_186_083_196_9, 0.467_913_934_572_691),
    (0.238_619_186_083_196_9, 0.467_913_934_572_691),
    (0.661_209_386_466_264_5, 0.360_761_573_048_138_6),
    (0.932_469_514_203_152, 0.171_324_492_379_170_35),
];

fn near(piece: &Piece, x: V3, n: V3, k: f64) -> Influence {
    let normal = piece.normal;
    let over = 1.0 / (4.0 * PI);
    // The height of the triangle above the point.
    let d = dot(sub(piece.corners[0], x), normal);
    let h = d.abs();
    let side = if h <= 1e-12 * piece.size {
        0.0
    } else {
        d.signum()
    };
    let turned = c64::from_polar(over, -k * h);
    let (mut single, mut double) = (c64::default(), c64::default());
    // Along the edges: of `G` times their outward normals, of `del G` around
    // them.
    let (mut out_of, mut around) = ([c64::default(); 3], c64::default());
    for i in 0..3 {
        let (a, b) = (piece.corners[i], piece.corners[(i + 1) % 3]);
        let edge = sub(b, a);
        let length = norm(edge);
        let along = edge.map(|v| v / length);
        let outward = cross(along, normal);
        let from = sub(a, x);
        let p = dot(from, outward);
        // Places on the edge by their distance from the foot of the point.
        let first = dot(from, along);
        let away = p.hypot(h).max(1e-9 * piece.size);
        graded(first, first + length, away, |s, w| {
            let r = (s * s + p * p + h * h).sqrt();
            let phi = turn(k * (s * s + p * p) / (r + h));
            single += turned * phi * (w * p / (r + h));
            double -= turned * (1.0 + J * (k * h) * phi) * (w * p * side / (r * (r + h)));
            let g = c64::from_polar(over * w / r, -k * r);
            for (o, v) in out_of.iter_mut().zip(outward) {
                *o += g * v;
            }
            let mut to = from;
            add(&mut to, s - first, along);
            let slope = -(J * k + 1.0 / r) * g / r;
            around += slope * dot(n, cross(along, to));
        });
    }
    let mut across = c64::default();
    for (o, n) in out_of.iter().zip(n) {
        across += *o * n;
    }
    let both = dot(n, normal);
    Influence {
        single,
        double,
        adjoint: -(double * both + across),
        hyper: single * (k * k * both) - around,
    }
}

/// `(1 - e^(-ju)) / (ju)`, which is one at zero.
fn turn(u: f64) -> c64 {
    if u.abs() < 1e-3 {
        c64::new(1.0 - u * u / 6.0, -0.5 * u)
    } else {
        c64::new(u.sin() / u, (u.cos() - 1.0) / u)
    }
}

/// Calls `each` with places from `a` to `b` and their weights. The pieces
/// between them grow with the distance from zero, from the size `scale` on.
/// Without a size or an end there are no such pieces, and no number.
fn graded(a: f64, b: f64, scale: f64, mut each: impl FnMut(f64, f64)) {
    if !(scale > 0.0 && a.is_finite() && b.is_finite()) {
        return each(f64::NAN, f64::NAN);
    }
    let mut low = a;
    while low < b {
        // The next border after `low`: 0, or a power of three times the
        // scale on either side.
        let high = if low >= 0.0 {
            let mut to = scale;
            while to <= low * (1.0 + 1e-9) {
                to *= 3.0;
            }
            to
        } else {
            let mut to = scale;
            while 3.0 * to < -low * (1.0 - 1e-9) {
                to *= 3.0;
            }
            if to < -low * (1.0 - 1e-9) {
                -to
            } else {
                0.0
            }
        };
        let high = high.min(b);
        let (middle, half) = (0.5 * (low + high), 0.5 * (high - low));
        for (t, w) in GAUSS {
            each(middle + half * t, half * w);
        }
        low = high;
    }
}

#[cfg(test)]
#[path = "influence_tests.rs"]
mod tests;
