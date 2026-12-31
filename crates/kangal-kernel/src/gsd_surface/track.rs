// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chains run by arc length (docs/design/gsd-depth.md §1): [`ArcTable`]
//! gives the point of a chain at a length, [`Track`] the
//! rotation-minimizing frame there (a spine), [`Rail`] where a guide
//! crosses the plane of a frame.

use super::{reflect, Chain, Frame, SurfError};
use crate::bspline::BsplineCurve;
use crate::tol;
use glam::DVec3;

/// Intervals a curve's length is integrated over.
const INTERVALS: usize = 64;

/// Samples of a guide per curve when its crossing with a plane is looked for.
const RAIL_SAMPLES: usize = 48;

/// How far past its end a guide still counts as crossing a plane.
const END_REACH: f64 = 10.0 * tol::LINEAR;

/// 5-point Gauss nodes and weights over `[-1, 1]`.
const GAUSS: [(f64, f64); 5] = [
    (-0.906_179_845_938_664, 0.236_926_885_056_189),
    (-0.538_469_310_105_683, 0.478_628_670_499_366),
    (0.0, 0.568_888_888_888_889),
    (0.538_469_310_105_683, 0.478_628_670_499_366),
    (0.906_179_845_938_664, 0.236_926_885_056_189),
];

fn arc(c: &BsplineCurve, a: f64, b: f64) -> f64 {
    let (m, h) = (0.5 * (a + b), 0.5 * (b - a));
    h * GAUSS
        .iter()
        .map(|(x, w)| w * c.d1(m + h * x).length())
        .sum::<f64>()
}

/// Curves end to end, run by their arc length.
#[derive(Clone, Debug)]
pub(super) struct ArcTable {
    pub curves: Vec<BsplineCurve>,
    /// Per curve, the length from the start to each of its interval ends.
    table: Vec<Vec<f64>>,
}

impl ArcTable {
    pub fn new(curves: &[BsplineCurve]) -> Result<ArcTable, SurfError> {
        let mut total = 0.0;
        let table: Vec<Vec<f64>> = curves
            .iter()
            .map(|c| {
                let [a, b] = c.domain();
                let t = |k: usize| a + (b - a) * k as f64 / INTERVALS as f64;
                let mut row = vec![total];
                for k in 0..INTERVALS {
                    total += arc(c, t(k), t(k + 1));
                    row.push(total);
                }
                row
            })
            .collect();
        if curves.is_empty() || !total.is_finite() || total <= tol::LINEAR {
            return Err(SurfError::Empty);
        }
        Ok(ArcTable {
            curves: curves.to_vec(),
            table,
        })
    }

    pub fn length(&self) -> f64 {
        self.table[self.table.len() - 1][INTERVALS]
    }

    /// The lengths at which one curve ends and the next starts.
    pub fn joints(&self) -> Vec<f64> {
        self.table[1..].iter().map(|r| r[0]).collect()
    }

    /// The lengths at the inner knots of the curves, where a curve is less
    /// smooth than elsewhere.
    pub fn knots(&self) -> Vec<f64> {
        let mut out = Vec::new();
        for (c, row) in self.curves.iter().zip(&self.table) {
            let [a, b] = c.domain();
            let step = (b - a) / INTERVALS as f64;
            for &t in c.knots().iter().filter(|t| **t > a && **t < b) {
                let k = (((t - a) / step) as usize).min(INTERVALS - 1);
                out.push(row[k] + arc(c, a + step * k as f64, t));
            }
        }
        out.dedup_by(|x, y| (*x - *y).abs() <= tol::LINEAR);
        out
    }

    /// The length from the start to the parameter `t` of curve `i`.
    pub fn length_to(&self, i: usize, t: f64) -> f64 {
        let (c, row) = (&self.curves[i], &self.table[i]);
        let [a, b] = c.domain();
        let step = (b - a) / INTERVALS as f64;
        let k = (((t - a) / step).max(0.0) as usize).min(INTERVALS - 1);
        row[k] + arc(c, a + step * k as f64, t.clamp(a, b))
    }

    /// The curve and its parameter at length `s`.
    pub fn locate(&self, s: f64) -> (usize, f64) {
        let s = s.clamp(0.0, self.length());
        let i = self
            .table
            .iter()
            .position(|r| s <= r[INTERVALS])
            .unwrap_or(self.table.len() - 1);
        let (c, row) = (&self.curves[i], &self.table[i]);
        let [a, b] = c.domain();
        let k = row
            .partition_point(|&v| v < s)
            .saturating_sub(1)
            .min(INTERVALS - 1);
        let t = |k: usize| a + (b - a) * k as f64 / INTERVALS as f64;
        let (lo, hi) = (t(k), t(k + 1));
        let mut x = lo + (hi - lo) * (s - row[k]) / (row[k + 1] - row[k]).max(1e-12);
        for _ in 0..8 {
            let speed = c.d1(x).length();
            if speed <= 1e-12 {
                break;
            }
            let step = (row[k] + arc(c, lo, x) - s) / speed;
            x = (x - step).clamp(lo, hi);
            if step.abs() <= 1e-14 * (1.0 + x.abs()) {
                break;
            }
        }
        (i, x)
    }

    /// The point, the unit tangent and the curvature vector at length `s`.
    pub fn at(&self, s: f64) -> (DVec3, DVec3, DVec3) {
        let (i, t) = self.locate(s);
        let [p, d1, d2] = self.curves[i].ders(t);
        let l = d1.length().max(1e-300);
        let u = d1 / l;
        (p, u, (d2 - u * d2.dot(u)) / (l * l))
    }
}

/// A tangent-continuous chain with its rotation-minimizing frame.
#[derive(Clone, Debug)]
pub(super) struct Track {
    pub arc: ArcTable,
    pub closed: bool,
    /// Frames at the interval ends of every curve, by length.
    seeds: Vec<(f64, Frame)>,
    /// The turn the frame gathers over a closed track.
    twist: f64,
}

impl Track {
    pub fn new(chain: &Chain) -> Result<Track, SurfError> {
        if !chain.smooth() {
            return Err(SurfError::GuideCorner);
        }
        let arc = ArcTable::new(&chain.curves)?;
        let mut seeds: Vec<(f64, Frame)> = Vec::new();
        for s in arc.table.iter().flatten().copied() {
            if seeds.last().is_some_and(|l| s - l.0 <= 1e-12) {
                continue;
            }
            let (at, t, _) = arc.at(s);
            if t == DVec3::ZERO || !t.is_finite() {
                return Err(SurfError::Degenerate);
            }
            let f = match seeds.last() {
                None => Frame {
                    at,
                    t,
                    r: t.any_orthonormal_vector(),
                },
                Some((_, p)) => reflect(p, at, t),
            };
            seeds.push((s, f));
        }
        let mut twist = 0.0;
        if chain.closed {
            let (a, b) = (seeds[0].1, seeds[seeds.len() - 1].1);
            twist = b.r.cross(a.r).dot(a.t).atan2(b.r.dot(a.r));
        }
        Ok(Track {
            arc,
            closed: chain.closed,
            seeds,
            twist,
        })
    }

    pub fn length(&self) -> f64 {
        self.arc.length()
    }

    /// The frame at length `s`.
    pub fn frame(&self, s: f64) -> Frame {
        let k = self
            .seeds
            .partition_point(|x| x.0 <= s)
            .saturating_sub(1)
            .min(self.seeds.len() - 1);
        let (at, t, _) = self.arc.at(s);
        let f = reflect(&self.seeds[k].1, at, t);
        turned(&f, self.twist * s / self.length())
    }

    /// The curvature vector at length `s`.
    pub fn curvature(&self, s: f64) -> DVec3 {
        self.arc.at(s).2
    }

    /// The length where the plane through `c` of normal `n` crosses the
    /// track, the crossing nearest `c`; within [`END_REACH`] of an end the
    /// end.
    pub fn crossing(&self, c: DVec3, n: DVec3) -> Option<f64> {
        let g = |s: f64| (self.arc.at(s).0 - c).dot(n);
        let ends = [self.seeds[0].0, self.seeds[self.seeds.len() - 1].0];
        let mut found: Vec<f64> = ends.into_iter().filter(|&s| g(s).abs() <= 1e-3).collect();
        for w in self.seeds.windows(2) {
            let (a, b) = ((w[0].1.at - c).dot(n), (w[1].1.at - c).dot(n));
            if a * b < 0.0 {
                found.push(root(&g, w[0].0, w[1].0));
            }
        }
        found.into_iter().min_by(|x, y| {
            let d = |s: f64| self.arc.at(s).0.distance(c);
            d(*x).total_cmp(&d(*y))
        })
    }

    /// The length of the point nearest `p`.
    pub fn nearest(&self, p: DVec3) -> f64 {
        let g = |s: f64| {
            let (q, t, _) = self.arc.at(s);
            (q - p).dot(t)
        };
        let k = (0..self.seeds.len())
            .min_by(|&i, &j| {
                let d = |i: usize| self.seeds[i].1.at.distance(p);
                d(i).total_cmp(&d(j))
            })
            .unwrap_or(0);
        let lo = self.seeds[k.saturating_sub(1)].0;
        let hi = self.seeds[(k + 1).min(self.seeds.len() - 1)].0;
        if g(lo) * g(hi) < 0.0 {
            root(&g, lo, hi)
        } else {
            self.seeds[k].0
        }
    }
}

/// `f` turned by `a` about its tangent.
pub(super) fn turned(f: &Frame, a: f64) -> Frame {
    if a == 0.0 {
        return *f;
    }
    Frame {
        r: (f.r * a.cos() + f.t.cross(f.r) * a.sin()).normalize(),
        ..*f
    }
}

/// The zero of `g` between `lo` and `hi`, where its signs differ.
pub(super) fn root(g: &dyn Fn(f64) -> f64, mut lo: f64, mut hi: f64) -> f64 {
    let (mut a, mut b) = (g(lo), g(hi));
    if a == 0.0 {
        return lo;
    }
    if b == 0.0 {
        return hi;
    }
    // Regula falsi, halving when it stalls on one side (Illinois).
    for k in 0..100 {
        let mid = if k % 3 == 2 {
            0.5 * (lo + hi)
        } else {
            (lo * b - hi * a) / (b - a)
        };
        let v = g(mid);
        if v == 0.0 || (hi - lo).abs() <= 1e-14 * (1.0 + hi.abs()) {
            return mid;
        }
        if v * a < 0.0 {
            hi = mid;
            b = v;
            a *= 0.5;
        } else {
            lo = mid;
            a = v;
            b *= 0.5;
        }
    }
    0.5 * (lo + hi)
}

/// A guide and samples of it, to find where it crosses planes.
#[derive(Clone, Debug)]
pub(super) struct Rail {
    curves: Vec<BsplineCurve>,
    samples: Vec<Vec<(f64, DVec3)>>,
}

impl Rail {
    pub fn new(chain: &Chain) -> Rail {
        let samples = chain
            .curves
            .iter()
            .map(|c| {
                let [a, b] = c.domain();
                (0..=RAIL_SAMPLES)
                    .map(|k| {
                        let t = a + (b - a) * k as f64 / RAIL_SAMPLES as f64;
                        (t, c.eval(t))
                    })
                    .collect()
            })
            .collect();
        Rail {
            curves: chain.curves.clone(),
            samples,
        }
    }

    /// Where the guide crosses the plane `off` beyond `f.at` along `f.t`,
    /// the crossing nearest `near`.
    pub fn cross(&self, f: &Frame, off: f64, near: DVec3) -> Option<DVec3> {
        let side = |p: DVec3| (p - f.at).dot(f.t) - off;
        let mut best: Option<DVec3> = None;
        let mut take = |p: DVec3| {
            if best.is_none_or(|b| p.distance(near) < b.distance(near)) {
                best = Some(p);
            }
        };
        for (c, pts) in self.curves.iter().zip(&self.samples) {
            for w in pts.windows(2) {
                let (a, b) = (side(w[0].1), side(w[1].1));
                if a.abs() <= END_REACH {
                    take(w[0].1);
                }
                if b.abs() <= END_REACH {
                    take(w[1].1);
                }
                if a * b < 0.0 {
                    take(c.eval(root(&|t| side(c.eval(t)), w[0].0, w[1].0)));
                }
            }
        }
        best
    }
}
