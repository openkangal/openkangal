// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fill of a boundary with three corners or more
//! (docs/design/gsd-depth.md §2): a map of the regular polygon with a side
//! per side of the boundary (a triangle, a square, a pentagon, ...).
//!
//! At every corner the two sides there and the directions they are left in
//! make one surface (a Boolean sum, its twist after Gregory); the surfaces
//! are mixed with weights that leave only the two corners of a side on that
//! side (Charrot and Gregory). The directions along a side run from the one
//! neighbouring side to the other and follow the side's support between, so
//! where the neighbours are themselves tangent to the support the fill is
//! tangent along the whole side, corners included. Where they are not, no
//! surface can be: the direction eases to theirs near the corner.
//!
//! Curvature is set by a last term per side, zero to the first order there
//! and to the second on the other sides.

use super::fill_rim::{step, Rim, Spot, TENSION_EASE};
use super::track::ArcTable;
use super::SurfError;
use crate::bspline::BsplineCurve;
use crate::gsd_ops::Continuity;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

/// Nodes along a side at which its data are read.
const NODES: usize = 128;

/// The share of a side near a corner where a direction the support cannot
/// have there, and a curvature, ease in.
const EASE: f64 = 0.1;

/// Step of the second difference across a side.
const ACROSS: f64 = 2e-3;

/// One side: its points and the directions into the fill, over `[0, 1]`.
struct Side {
    point: BsplineCurve,
    into: BsplineCurve,
    /// The height the second derivative lacks, along the support's normal.
    lift: Option<BsplineCurve>,
}

pub(super) struct Polygon {
    n: usize,
    sides: Vec<Side>,
}

/// The curves of side `side` with their share of its length.
struct Run {
    curves: Vec<usize>,
    arc: ArcTable,
}

impl Run {
    fn spot(&self, rim: &Rim<'_>, x: f64) -> Spot {
        let (k, t) = self.arc.locate(x * self.arc.length());
        rim.spot_on(self.curves[k], t)
    }

    /// The spot, and how far along its own curve it is, 0 to 1.
    fn spot_and_share(&self, rim: &Rim<'_>, x: f64) -> (Spot, f64) {
        let (k, t) = self.arc.locate(x * self.arc.length());
        let [a, b] = self.arc.curves[k].domain();
        (rim.spot_on(self.curves[k], t), (t - a) / (b - a))
    }

    /// Even nodes and every joint of the side.
    fn nodes(&self) -> Vec<f64> {
        let mut out: Vec<f64> = (0..=NODES).map(|k| k as f64 / NODES as f64).collect();
        for j in self.arc.joints() {
            let x = j / self.arc.length();
            let k = (x * NODES as f64).round() as usize;
            if k > 0 && k < NODES {
                out[k] = x;
            }
        }
        out
    }
}

impl Polygon {
    /// `corners`: the curves that start at a corner, in order.
    pub fn new(rim: &Rim<'_>, corners: &[usize]) -> Result<Polygon, SurfError> {
        let n = corners.len();
        let count = rim.arc.curves.len();
        let runs = (0..n)
            .map(|k| {
                let (a, b) = (corners[k], corners[(k + 1) % n]);
                let len = (b + count - a - 1) % count + 1;
                let curves: Vec<usize> = (0..len).map(|i| (a + i) % count).collect();
                let arc = ArcTable::new(
                    &curves
                        .iter()
                        .map(|&i| rim.arc.curves[i].clone())
                        .collect::<Vec<_>>(),
                )?;
                Ok(Run { curves, arc })
            })
            .collect::<Result<Vec<_>, SurfError>>()?;
        // Along a side at its start and its end, per unit of its share.
        let ends: Vec<[DVec3; 2]> = runs
            .iter()
            .map(|r| {
                let l = r.arc.length();
                [r.spot(rim, 0.0).t * l, r.spot(rim, 1.0).t * l]
            })
            .collect();
        let sides = runs
            .iter()
            .enumerate()
            .map(|(k, run)| {
                // The neighbours leave the side's two corners this way.
                let (from, to) = (-ends[(k + n - 1) % n][1], ends[(k + 1) % n][0]);
                // The corners belong to both sides: the tension comes up from
                // them.
                let up = |x: f64| step(x / TENSION_EASE) * step((1.0 - x) / TENSION_EASE);
                let steered = |x: f64| {
                    let (spot, along) = run.spot_and_share(rim, x);
                    let pull = 1.0 + (rim.tension(spot.curve, along) - 1.0) * up(x);
                    rim.steered(&spot, from.lerp(to, x), pull)
                };
                let (miss0, miss1) = (from - steered(0.0), to - steered(1.0));
                let at = run.nodes();
                let into: Vec<DVec3> = at
                    .iter()
                    .map(|&x| {
                        steered(x)
                            + miss0 * (1.0 - step(x / EASE))
                            + miss1 * (1.0 - step((1.0 - x) / EASE))
                    })
                    .collect();
                let point: Vec<DVec3> = at.iter().map(|&x| run.spot(rim, x).at).collect();
                Ok(Side {
                    point: BsplineCurve::interpolate_at(&point, &at, 3, false)?,
                    into: BsplineCurve::interpolate_at(&into, &at, 3, false)?,
                    lift: None,
                })
            })
            .collect::<Result<Vec<_>, SurfError>>()?;
        let mut out = Polygon { n, sides };
        let lifts = runs
            .iter()
            .enumerate()
            .map(|(k, run)| out.lift(rim, k, run))
            .collect::<Result<Vec<_>, _>>()?;
        for (side, lift) in out.sides.iter_mut().zip(lifts) {
            side.lift = lift;
        }
        Ok(out)
    }

    /// The curvature side `k` lacks, when it is to have its support's.
    fn lift(&self, rim: &Rim<'_>, k: usize, run: &Run) -> Result<Option<BsplineCurve>, SurfError> {
        if run
            .curves
            .iter()
            .all(|&c| rim.continuity(c) != Continuity::Curvature)
        {
            return Ok(None);
        }
        let (a, b) = (self.vertex(k), self.vertex(k + 1));
        let inward = -self.normal(k);
        let at = run.nodes();
        let lack: Vec<DVec3> = at
            .iter()
            .map(|&x| {
                let spot = run.spot(rim, x);
                let ease = step(x / EASE) * step((1.0 - x) / EASE);
                if ease == 0.0 || rim.continuity(spot.curve) != Continuity::Curvature {
                    return DVec3::ZERO;
                }
                let foot = a.lerp(b, x);
                let h = ACROSS;
                let f = |k: f64| self.at(foot + inward * (k * h));
                let (f0, f1, f2, f3, f4) = (f(0.0), f(1.0), f(2.0), f(3.0), f(4.0));
                let v = (-25.0 * f0 + 48.0 * f1 - 36.0 * f2 + 16.0 * f3 - 3.0 * f4) / (12.0 * h);
                let w =
                    (35.0 * f0 - 104.0 * f1 + 114.0 * f2 - 56.0 * f3 + 11.0 * f4) / (12.0 * h * h);
                rim.held(&spot, v)
                    .map_or(DVec3::ZERO, |s| s.n * ((s.bend(v) - w.dot(s.n)) * ease))
            })
            .collect();
        Ok(Some(BsplineCurve::interpolate_at(&lack, &at, 3, false)?))
    }

    /// The outward normal of side `k` (the polygon has the inner radius 1).
    fn normal(&self, k: usize) -> DVec2 {
        DVec2::from_angle(TAU * k as f64 / self.n as f64)
    }

    /// Where side `k` starts.
    pub fn vertex(&self, k: usize) -> DVec2 {
        let half = PI / self.n as f64;
        DVec2::from_angle(TAU * k as f64 / self.n as f64 - half) / half.cos()
    }

    /// The distances of `x` from the sides.
    fn distances(&self, x: DVec2) -> Vec<f64> {
        (0..self.n)
            .map(|k| {
                let d = 1.0 - x.dot(self.normal(k));
                if d < 1e-13 {
                    0.0
                } else {
                    d
                }
            })
            .collect()
    }

    /// The fill at the point `x` of the polygon.
    pub fn at(&self, x: DVec2) -> DVec3 {
        let n = self.n;
        let d = self.distances(x);
        let next = |k: usize| (k + 1) % n;
        let last = |k: usize| (k + n - 1) % n;
        // Along side k: 0 on the side before, 1 on the side after.
        let share = |k: usize| {
            let (a, b) = (d[last(k)], d[next(k)]);
            if a + b <= 0.0 {
                0.5
            } else {
                a / (a + b)
            }
        };
        // The place in corner k's surface. A triangle is run by its own
        // coordinates, which carry each corner to the opposite side: by
        // shares the middle would come to lie on that side.
        let place = |k: usize| {
            if n == 3 {
                (d[last(k)] / 3.0, d[k] / 3.0)
            } else {
                (share(k), 1.0 - share(last(k)))
            }
        };
        let mut out = DVec3::ZERO;
        let mut total = 0.0;
        // Corner k is between side k - 1 and side k.
        for k in 0..n {
            let weight: f64 = (0..n)
                .filter(|&j| j != k && j != last(k))
                .map(|j| d[j] * d[j])
                .product();
            if weight > 0.0 {
                let (x, y) = place(k);
                out += self.corner(k, x, y) * weight;
                total += weight;
            }
        }
        if total <= 0.0 {
            // On a corner every weight but its own is zero; its own is not.
            return self.sides[0].point.start();
        }
        out /= total;
        for (k, side) in self.sides.iter().enumerate() {
            let Some(lift) = &side.lift else {
                continue;
            };
            let own = d[k].powi(3);
            let only: f64 = (0..n)
                .filter(|&j| j != k)
                .map(|j| {
                    let o = d[j].powi(3);
                    if o <= 0.0 {
                        0.0
                    } else {
                        o / (o + own)
                    }
                })
                .product();
            out += lift.eval(share(k)) * (0.5 * d[k] * d[k] * only);
        }
        out
    }

    /// The surface of corner `k`: `x` along side `k` from the corner, `y`
    /// back along the side before.
    fn corner(&self, k: usize, x: f64, y: f64) -> DVec3 {
        let a = &self.sides[k];
        let b = &self.sides[(k + self.n - 1) % self.n];
        let corner = a.point.start();
        // Out of the corner along each side.
        let (q0, s0) = (a.into.start(), b.into.end());
        let (qx, sy) = (a.into.d1(0.0), -b.into.d1(1.0));
        let twist = if x + y <= tol::PARAM {
            0.5 * (qx + sy)
        } else {
            (sy * x + qx * y) / (x + y)
        };
        a.point.eval(x) + a.into.eval(x) * y + b.point.eval(1.0 - y) + b.into.eval(1.0 - y) * x
            - corner
            - q0 * y
            - s0 * x
            - twist * (x * y)
    }

    /// Zero to the second order on every side.
    pub fn bump(&self, x: DVec2) -> f64 {
        self.distances(x).iter().map(|d| d * d * d).product()
    }
}
