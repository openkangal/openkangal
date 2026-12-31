// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which facets a place may touch soon: a grid of cubes with the facets that
//! reach into each. Good for as long as nothing moved by more than half the
//! reach.

use super::Facet;
use crate::coupling::vec3::{dot, sub, V3};

/// The box around points.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub lo: V3,
    pub hi: V3,
}

impl Bounds {
    pub fn of(points: impl Iterator<Item = V3>) -> Bounds {
        let empty = Bounds {
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
        };
        points.fold(empty, |b, p| Bounds {
            lo: [0, 1, 2].map(|k| b.lo[k].min(p[k])),
            hi: [0, 1, 2].map(|k| b.hi[k].max(p[k])),
        })
    }

    pub fn grown(self, by: f64) -> Bounds {
        Bounds {
            lo: self.lo.map(|v| v - by),
            hi: self.hi.map(|v| v + by),
        }
    }

    /// What both have in common; `None` when they are apart.
    pub fn common(&self, other: &Bounds) -> Option<Bounds> {
        let out = Bounds {
            lo: [0, 1, 2].map(|k| self.lo[k].max(other.lo[k])),
            hi: [0, 1, 2].map(|k| self.hi[k].min(other.hi[k])),
        };
        (0..3).all(|k| out.lo[k] <= out.hi[k]).then_some(out)
    }

    pub fn has(&self, p: V3) -> bool {
        (0..3).all(|k| p[k] >= self.lo[k] && p[k] <= self.hi[k])
    }
}

type Cube = [i32; 3];

/// Facets by cubes.
pub struct Grid {
    size: f64,
    /// Rising by cube, then by facet.
    entries: Vec<(Cube, u32)>,
}

impl Grid {
    /// `facets` with their corners at `x`, each reaching `reach` further, as
    /// far as they are in `within`.
    pub fn new(
        facets: &[Facet],
        x: &dyn Fn(u32) -> V3,
        size: f64,
        reach: f64,
        within: &Bounds,
    ) -> Grid {
        let mut out = Grid {
            size,
            entries: Vec::new(),
        };
        for (i, f) in facets.iter().enumerate() {
            let own = Bounds::of(f.iter().map(|&n| x(n))).grown(reach);
            let Some(own) = own.common(within) else {
                continue;
            };
            let (lo, hi) = (out.cube(own.lo), out.cube(own.hi));
            for a in lo[0]..=hi[0] {
                for b in lo[1]..=hi[1] {
                    for c in lo[2]..=hi[2] {
                        out.entries.push(([a, b, c], i as u32));
                    }
                }
            }
        }
        out.entries.sort_unstable();
        out
    }

    fn cube(&self, p: V3) -> Cube {
        p.map(|v| (v / self.size).floor() as i32)
    }

    /// The facets that reach into the cube of `p`, rising.
    pub fn at(&self, p: V3) -> impl Iterator<Item = u32> + '_ {
        let cube = self.cube(p);
        let from = self.entries.partition_point(|e| e.0 < cube);
        self.entries[from..]
            .iter()
            .take_while(move |e| e.0 == cube)
            .map(|e| e.1)
    }
}

/// The point of the triangle nearest to `p` as weights of its corners.
/// C. Ericson, Real-Time Collision Detection (2005), by the regions around it.
pub fn nearest(p: V3, [a, b, c]: [V3; 3]) -> V3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let whole = va + vb + vc;
    [va / whole, vb / whole, vc / whole]
}
