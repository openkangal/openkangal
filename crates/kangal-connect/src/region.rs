// SPDX-License-Identifier: AGPL-3.0-or-later
//! The common area of two flat regions with holes
//! (docs/design/connections.md, "Common area").
//!
//! A region is the sum, over its boundary edges with their signs, of what
//! lies below each edge. The common area of two regions is then the sum
//! over all pairs of edges of the area below both, a closed form without
//! any clipping: nothing can go wrong on coincident or touching boundaries.
//!
//! Circles are sampled so that the polygon has the circle's area: the area
//! of a whole disc, and of a disc cut out of another region, is exact.

use glam::{DVec2, DVec3};
use kangal_geom::brep::{Edge, Face, Solid};
use kangal_geom::curve::Curve;
use kangal_geom::uv::{loop_points, sample_edge};

/// Segments of a full turn of a curved boundary.
pub(crate) const SEGMENTS: usize = 256;

/// Strips the second region is sorted into along `x`.
const STRIPS: usize = 128;

/// A region bounded by closed polygons (the holes run the other way than
/// the outer boundary).
#[derive(Clone, Debug, Default)]
pub(crate) struct Region {
    edges: Vec<[DVec2; 2]>,
    pub lo: DVec2,
    pub hi: DVec2,
}

/// The common part of two regions.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Common {
    pub area: f64,
    pub centre: DVec2,
}

impl Region {
    pub fn new(loops: &[Vec<DVec2>]) -> Region {
        let signed: f64 = loops
            .iter()
            .map(|l| {
                (0..l.len())
                    .map(|i| (l[i] - l[0]).perp_dot(l[(i + 1) % l.len()] - l[0]))
                    .sum::<f64>()
            })
            .sum();
        let mut edges = Vec::new();
        let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for l in loops {
            for i in 0..l.len() {
                let (p, q) = (l[i], l[(i + 1) % l.len()]);
                edges.push(if signed >= 0.0 { [p, q] } else { [q, p] });
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        Region { edges, lo, hi }
    }

    /// The region moved by `d`.
    pub fn moved(&self, d: DVec2) -> Region {
        Region {
            edges: self.edges.iter().map(|e| [e[0] + d, e[1] + d]).collect(),
            lo: self.lo + d,
            hi: self.hi + d,
        }
    }

    /// The common part of this region and `o`.
    pub fn common(&self, o: &Region) -> Common {
        let lo = self.lo.max(o.lo);
        let hi = self.hi.min(o.hi);
        if !(lo.x < hi.x && lo.y < hi.y) {
            return Common::default();
        }
        // Work about the middle of the common box: the parts below it
        // cancel, and small numbers cancel best.
        let mid = (lo + hi) / 2.0;
        let sides = |r: &Region| -> Vec<Below> {
            r.edges
                .iter()
                .filter_map(|e| Below::new(e[0] - mid, e[1] - mid))
                .collect()
        };
        let (mine, theirs) = (sides(self), sides(o));
        let half = (hi - lo) / 2.0;
        let width = 2.0 * half.x / STRIPS as f64;
        let strip = |x: f64| {
            ((x + half.x) / width)
                .floor()
                .clamp(0.0, STRIPS as f64 - 1.0) as usize
        };
        let mut strips: Vec<Vec<&Below>> = vec![Vec::new(); STRIPS];
        for f in &theirs {
            // An edge wholly below the common box: the other region's edges
            // over it cancel.
            if f.x1 <= -half.x || f.x0 >= half.x || f.y0.max(f.y1) <= -half.y {
                continue;
            }
            for s in &mut strips[strip(f.x0)..=strip(f.x1)] {
                s.push(f);
            }
        }
        let mut sum = [0.0f64; 3];
        for e in &mine {
            if e.x1 <= -half.x || e.x0 >= half.x || e.y0.max(e.y1) <= -half.y {
                continue;
            }
            for (k, s) in strips
                .iter()
                .enumerate()
                .take(strip(e.x1) + 1)
                .skip(strip(e.x0))
            {
                let left = (-half.x + k as f64 * width).max(e.x0);
                let right = (-half.x + (k + 1) as f64 * width).min(half.x).min(e.x1);
                for f in s {
                    let (a, b) = (left.max(f.x0), right.min(f.x1));
                    if a < b {
                        let m = below_both(e, f, a, b, -half.y);
                        let sign = e.sign * f.sign;
                        for (t, m) in sum.iter_mut().zip(m) {
                            *t += sign * m;
                        }
                    }
                }
            }
        }
        if sum[0] <= 0.0 {
            return Common::default();
        }
        Common {
            area: sum[0],
            centre: mid + DVec2::new(sum[1], sum[2]) / sum[0],
        }
    }
}

/// What lies below an edge, counted `sign` times.
#[derive(Clone, Copy, Debug)]
struct Below {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    sign: f64,
}

impl Below {
    /// `None` for an upright edge: nothing lies below it.
    fn new(p: DVec2, q: DVec2) -> Option<Below> {
        // Counter-clockwise, the material is above an edge running to +x.
        if p.x < q.x {
            Some(Below {
                x0: p.x,
                x1: q.x,
                y0: p.y,
                y1: q.y,
                sign: -1.0,
            })
        } else if q.x < p.x {
            Some(Below {
                x0: q.x,
                x1: p.x,
                y0: q.y,
                y1: p.y,
                sign: 1.0,
            })
        } else {
            None
        }
    }

    fn at(&self, x: f64) -> f64 {
        let t = (x - self.x0) / (self.x1 - self.x0);
        self.y0 + t * (self.y1 - self.y0)
    }
}

/// Area and first moments (about `x` and `y` = 0) of what lies below both
/// edges and above `floor`, over `a..b`.
fn below_both(e: &Below, f: &Below, a: f64, b: f64, floor: f64) -> [f64; 3] {
    let (ea, eb, fa, fb) = (e.at(a), e.at(b), f.at(a), f.at(b));
    let (da, db) = (ea - fa, eb - fb);
    let piece = |x0: f64, x1: f64, y0: f64, y1: f64| {
        // Below the floor nothing counts; an edge crossing it is split.
        let (h0, h1) = (y0 - floor, y1 - floor);
        if h0 <= 0.0 && h1 <= 0.0 {
            return [0.0; 3];
        }
        let (mut x0, mut x1, mut h0, mut h1) = (x0, x1, h0, h1);
        if h0 < 0.0 {
            x0 += (x1 - x0) * h0 / (h0 - h1);
            h0 = 0.0;
        } else if h1 < 0.0 {
            x1 = x0 + (x1 - x0) * h0 / (h0 - h1);
            h1 = 0.0;
        }
        let w = x1 - x0;
        let area = w * (h0 + h1) / 2.0;
        let mx = w * (2.0 * x0 * h0 + x0 * h1 + x1 * h0 + 2.0 * x1 * h1) / 6.0;
        let my = w * (h0 * h0 + h0 * h1 + h1 * h1) / 6.0 + floor * area;
        [area, mx, my]
    };
    if da * db < 0.0 {
        let x = a + (b - a) * da / (da - db);
        let y = e.at(x);
        let l = piece(a, x, ea.min(fa), y);
        let r = piece(x, b, y, eb.min(fb));
        [l[0] + r[0], l[1] + r[1], l[2] + r[2]]
    } else {
        piece(a, b, ea.min(fa), eb.min(fb))
    }
}

/// The boundary of a flat face as polygons, every point through `flat`.
/// The second value: whether it has only lines and circles.
pub(crate) fn flat_loops(
    solid: &Solid,
    face: &Face,
    flat: impl Fn(DVec3) -> DVec2,
) -> (Vec<Vec<DVec2>>, bool) {
    let mut plain = true;
    let mut samples: Vec<Vec<DVec3>> = vec![Vec::new(); solid.edges.len()];
    for ce in face.loops.iter().flatten() {
        let e = &solid.edges[ce.edge];
        plain &= matches!(e.curve, Curve::Line(_) | Curve::Circle(_));
        if samples[ce.edge].is_empty() {
            samples[ce.edge] = equal_area_samples(solid, e);
        }
    }
    let loops = face
        .loops
        .iter()
        .map(|l| loop_points(l, &samples).into_iter().map(&flat).collect())
        .collect();
    (loops, plain)
}

/// The samples of an edge; those of a circle moved out so that the polygon
/// through them holds the area of the arc's sector. The ends of an open arc
/// stay.
fn equal_area_samples(solid: &Solid, e: &Edge) -> Vec<DVec3> {
    let mut pts = sample_edge(solid, e, SEGMENTS);
    let Curve::Circle(c) = &e.curve else {
        return pts;
    };
    let n = pts.len() - 1;
    let step = (e.t1 - e.t0) / n as f64;
    let sin = step.sin();
    if n < 2 || sin <= 0.0 {
        return pts;
    }
    let out = |p: DVec3, f: f64| c.center + (p - c.center) * f;
    if e.is_closed() {
        let f = (step / sin).sqrt();
        for p in &mut pts {
            *p = out(*p, f);
        }
    } else {
        // Two triangles with one corner that stays, n - 2 with none:
        // (n - 2) sin f² + 2 sin f = n step.
        let m = (n - 2) as f64;
        let k = n as f64 * step / sin;
        let f = k / (1.0 + (1.0 + m * k).sqrt());
        for p in &mut pts[1..n] {
            *p = out(*p, f);
        }
    }
    pts
}

#[cfg(test)]
#[path = "region_tests.rs"]
mod tests;
