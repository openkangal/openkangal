// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether one part stands in the way of another (docs/design/taking-apart.md,
//! "What blocks what"): looking along the way, a piece of the other lies ahead
//! of a piece of the part, on a spot wider than what touching parts cover.

use crate::clash::thread::Ring;
use glam::{DVec2, DVec3};
use kangal_kernel::triangle::closest_on_triangle;

type Tri = [DVec3; 3];

/// The body of a part as triangles, with its box.
#[derive(Clone, Debug, Default)]
pub struct Piece {
    pub tris: Vec<Tri>,
    pub lo: DVec3,
    pub hi: DVec3,
}

impl Piece {
    pub fn new(tris: Vec<Tri>) -> Option<Piece> {
        let mut all = tris.iter().flatten().copied();
        let first = all.next()?;
        let (lo, hi) = all.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        Some(Piece { tris, lo, hi })
    }

    /// From where to where it reaches along `d`.
    pub fn span(&self, d: DVec3) -> [f64; 2] {
        let middle = (self.lo + self.hi) / 2.0;
        let half = (self.hi - self.lo) / 2.0;
        let reach = half.dot(d.abs());
        [middle.dot(d) - reach, middle.dot(d) + reach]
    }
}

/// The most points on a side of the grid a pair is looked at with. A spot
/// narrower than three of its steps is not seen between two large parts.
const MOST: f64 = 384.0;

/// Two directions square to `d`.
fn across(d: DVec3) -> (DVec3, DVec3) {
    d.any_orthonormal_pair()
}

/// Does `q` stand in the way of `p` when `p` goes along `d` without end?
/// `band`: what lies ahead by less, or on a spot narrower than this, touches.
/// `rings`: where a screw of one crosses the hole of the other; along their
/// axis that does not hold it.
pub(crate) fn blocks(p: &Piece, q: &Piece, d: DVec3, band: f64, rings: &[Ring]) -> bool {
    if q.span(d)[1] <= p.span(d)[0] + band {
        return false;
    }
    let (u, v) = across(d);
    let on = |piece: &Piece, a: DVec3| piece.span(a);
    let ranges = [u, v].map(|a| {
        let ([a0, a1], [b0, b1]) = (on(p, a), on(q, a));
        [a0.max(b0), a1.min(b1)]
    });
    let size = DVec2::new(ranges[0][1] - ranges[0][0], ranges[1][1] - ranges[1][0]);
    if size.min_element() <= band {
        return false;
    }
    // Three points in a row stand for a spot as wide as the band.
    let step = (band / 2.0).max(size.max_element() / MOST);
    let from = DVec2::new(ranges[0][0], ranges[1][0]);
    let count = (size / step).floor().as_uvec2() + glam::UVec2::ONE;
    let (nu, nv) = (count.x as usize, count.y as usize);
    let grid = Grid {
        u,
        v,
        d,
        from,
        step,
        nu,
        nv,
    };
    // Where the part begins, and where the other one ends.
    let back = grid.depths(&p.tris, f64::INFINITY, f64::min);
    let front = grid.depths(&q.tris, f64::NEG_INFINITY, f64::max);
    let rings: Vec<&Ring> = rings.iter().filter(|r| r.along(d)).collect();
    let held = |i: usize, j: usize| {
        let k = j * nu + i;
        if front[k] <= back[k] + band {
            return false;
        }
        let at = u * (from.x + i as f64 * step) + v * (from.y + j as f64 * step);
        !rings.iter().any(|r| r.has(at))
    };
    let spot = |i: usize, j: usize| (0..3).all(|b| (0..3).all(|a| held(i + a, j + b)));
    (0..nv.saturating_sub(2)).any(|j| (0..nu.saturating_sub(2)).any(|i| spot(i, j)))
}

/// Points in rows square to a way, `nu` along `u` and `nv` along `v`.
pub(super) struct Grid {
    pub(super) u: DVec3,
    pub(super) v: DVec3,
    pub(super) d: DVec3,
    pub(super) from: DVec2,
    pub(super) step: f64,
    pub(super) nu: usize,
    pub(super) nv: usize,
}

impl Grid {
    /// The depth of the triangles along the way over each point of the grid.
    pub(super) fn depths(&self, tris: &[Tri], none: f64, best: fn(f64, f64) -> f64) -> Vec<f64> {
        let mut out = vec![none; self.nu * self.nv];
        for t in tris {
            let flat =
                t.map(|p| (DVec2::new(p.dot(self.u), p.dot(self.v)) - self.from) / self.step);
            let deep = t.map(|p| p.dot(self.d));
            let area = (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]);
            if area.abs() < 1e-12 {
                continue;
            }
            let lo = flat[0].min(flat[1]).min(flat[2]).ceil().max(DVec2::ZERO);
            let hi = flat[0].max(flat[1]).max(flat[2]).floor();
            let hi = hi.min(DVec2::new(self.nu as f64 - 1.0, self.nv as f64 - 1.0));
            if lo.x > hi.x || lo.y > hi.y {
                continue;
            }
            for j in lo.y as usize..=hi.y as usize {
                for i in lo.x as usize..=hi.x as usize {
                    let at = DVec2::new(i as f64, j as f64);
                    let share = |a: DVec2, b: DVec2| (a - at).perp_dot(b - at) / area;
                    let w = [
                        share(flat[1], flat[2]),
                        share(flat[2], flat[0]),
                        share(flat[0], flat[1]),
                    ];
                    if w.iter().any(|w| *w < -1e-9) {
                        continue;
                    }
                    let k = j * self.nu + i;
                    let depth = w[0] * deep[0] + w[1] * deep[1] + w[2] * deep[2];
                    out[k] = best(out[k], depth);
                }
            }
        }
        out
    }
}

/// Do two parts come within `band` of each other?
pub fn touch(p: &Piece, q: &Piece, band: f64) -> bool {
    let apart = (q.lo - p.hi).max(p.lo - q.hi).max(DVec3::ZERO);
    if apart.length() > band {
        return false;
    }
    let near = |piece: &Piece, other: &Piece| -> Vec<Tri> {
        let (lo, hi) = (other.lo - DVec3::splat(band), other.hi + DVec3::splat(band));
        let meets = |t: &&Tri| {
            let (a, b) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            a.cmple(hi).all() && b.cmpge(lo).all()
        };
        piece.tris.iter().filter(meets).copied().collect()
    };
    let (of_p, of_q) = (near(p, q), near(q, p));
    // Corner to face, or an edge through a face: enough for faces that lie on
    // each other and for bodies that cross.
    let corner = |a: &[Tri], b: &[Tri]| {
        a.iter().flatten().any(|c| {
            let near = |t: &Tri| closest_on_triangle(*c, *t).distance(*c) <= band;
            b.iter().any(near)
        })
    };
    let through = |a: &[Tri], b: &[Tri]| {
        a.iter().any(|t| {
            let sides = [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])];
            b.iter()
                .any(|f| sides.iter().any(|(x, y)| crosses(*x, *y, f)))
        })
    };
    corner(&of_p, &of_q) || corner(&of_q, &of_p) || through(&of_p, &of_q) || through(&of_q, &of_p)
}

/// Does the way from `a` to `b` go through triangle `t`?
fn crosses(a: DVec3, b: DVec3, t: &Tri) -> bool {
    let normal = (t[1] - t[0]).cross(t[2] - t[0]);
    let (da, db) = ((a - t[0]).dot(normal), (b - t[0]).dot(normal));
    if da * db > 0.0 || da == db {
        return false;
    }
    let at = a + (b - a) * (da / (da - db));
    let turn = |i: usize| (t[(i + 1) % 3] - t[i]).cross(at - t[i]).dot(normal) >= 0.0;
    (0..3).all(turn)
}
