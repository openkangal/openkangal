// SPDX-License-Identifier: AGPL-3.0-or-later
//! Couplings by hand (docs/design/gsd-depth.md §1): points of the sections
//! that must lie on one row of the surface. The parameter of every section is
//! run by a smooth increasing map that takes the coupling's common parameter
//! to its place on that section, so the surface has no crease along the
//! coupling and needs no more faces for it.

use super::cardinal::Cardinal;
use super::track::root;
use super::SurfError;
use crate::bspline::{BsplineCurve, Skin};
use glam::DVec3;

/// How near a section a coupling point must be.
const REACH: f64 = 1e-3;

/// Samples of a map when it is checked to increase.
const CHECKS: usize = 256;

/// The least slope of the smooth map; below it the monotone one is taken.
const LEAST_SLOPE: f64 = 0.05;

/// Knots of a round map before and after the turn it is used in: an end
/// fades by a factor of 0.27 from knot to knot.
const ROUND_KNOTS: usize = 18;

/// An increasing map of a section's parameter.
#[derive(Clone, Debug)]
pub(crate) struct Along {
    x: Vec<f64>,
    y: Vec<f64>,
    /// `None`: the identity.
    kind: Option<Kind>,
}

#[derive(Clone, Debug)]
enum Kind {
    Smooth(Cardinal),
    /// Slopes at the knots of the monotone cubic.
    Monotone(Vec<f64>),
}

impl Along {
    pub fn identity() -> Along {
        Along {
            x: Vec::new(),
            y: Vec::new(),
            kind: None,
        }
    }

    /// Through the knots `x` to `y`, both increasing, used over `[a, b]`.
    pub(crate) fn through(x: Vec<f64>, y: Vec<f64>, [a, b]: [f64; 2]) -> Along {
        if x == y {
            return Along::identity();
        }
        let spline = Cardinal::new(&x, [false, false]);
        let rising = (0..=CHECKS).all(|k| {
            let w = spline.slope(a + (b - a) * k as f64 / CHECKS as f64);
            w.values.iter().zip(&y).map(|(w, y)| w * y).sum::<f64>() > LEAST_SLOPE
        });
        let kind = if rising {
            Kind::Smooth(spline)
        } else {
            Kind::Monotone(slopes(&x, &y))
        };
        Along {
            x,
            y,
            kind: Some(kind),
        }
    }

    /// The section's own parameter at the common parameter `u`.
    pub fn at(&self, u: f64) -> f64 {
        match &self.kind {
            None => u,
            Some(Kind::Smooth(c)) => {
                let w = c.value(u);
                w.values.iter().zip(&self.y).map(|(w, y)| w * y).sum()
            }
            Some(Kind::Monotone(m)) => {
                let k = self
                    .x
                    .partition_point(|&v| v <= u)
                    .saturating_sub(1)
                    .min(self.x.len() - 2);
                let h = self.x[k + 1] - self.x[k];
                let t = ((u - self.x[k]) / h).clamp(0.0, 1.0);
                let (t2, t3) = (t * t, t * t * t);
                self.y[k] * (2.0 * t3 - 3.0 * t2 + 1.0)
                    + self.y[k + 1] * (3.0 * t2 - 2.0 * t3)
                    + h * (m[k] * (t3 - 2.0 * t2 + t) + m[k + 1] * (t3 - t2))
            }
        }
    }

    /// The common parameter in `[a, b]` (or a period either side) of the
    /// section's own `v`.
    pub fn back(&self, v: f64, [a, b]: [f64; 2]) -> f64 {
        if self.kind.is_none() {
            return v;
        }
        let (lo, hi) = (a - 0.5 * (b - a), b + 0.5 * (b - a));
        let (lo, hi) = (lo.max(self.x[0]), hi.min(self.x[self.x.len() - 1]));
        let g = |u: f64| self.at(u) - v;
        if g(lo) >= 0.0 {
            lo
        } else if g(hi) <= 0.0 {
            hi
        } else {
            root(&g, lo, hi)
        }
    }
}

/// Slopes at the knots that keep a cubic between them increasing (the
/// weighted harmonic mean of the chords on either side).
fn slopes(x: &[f64], y: &[f64]) -> Vec<f64> {
    let n = x.len();
    let d: Vec<f64> = (0..n - 1)
        .map(|k| (y[k + 1] - y[k]) / (x[k + 1] - x[k]))
        .collect();
    (0..n)
        .map(|k| {
            if k == 0 {
                d[0]
            } else if k == n - 1 {
                d[n - 2]
            } else {
                let (h0, h1) = (x[k] - x[k - 1], x[k + 1] - x[k]);
                let (w0, w1) = (2.0 * h1 + h0, h1 + 2.0 * h0);
                (w0 + w1) / (w0 / d[k - 1] + w1 / d[k])
            }
        })
        .collect()
}

/// The map of every section of `skin` (its curves `curves`) that brings the
/// points of each coupling to one common parameter.
pub(super) fn maps(
    skin: &Skin,
    curves: &[BsplineCurve],
    couplings: &[Vec<DVec3>],
) -> Result<Vec<Along>, SurfError> {
    if couplings.is_empty() {
        return Ok(vec![Along::identity(); curves.len()]);
    }
    let [a, b] = skin.surface.domain()[0];
    let period = b - a;
    // A smooth closed section has no start to keep.
    let round = skin.closed && skin.couplings.is_empty();
    // Per coupling, its place on every section and their mean.
    let mut rows: Vec<(f64, Vec<f64>)> = Vec::with_capacity(couplings.len());
    for (coupling, points) in couplings.iter().enumerate() {
        if points.len() != curves.len() {
            return Err(SurfError::CouplingPoints { coupling });
        }
        let mut own: Vec<f64> = Vec::with_capacity(points.len());
        for (section, (c, &p)) in curves.iter().zip(points).enumerate() {
            let (t, q) = c.closest(p);
            if q.distance(p) > REACH {
                return Err(SurfError::CouplingOff { coupling, section });
            }
            let near = if round { own.first().copied() } else { None };
            own.push(near.map_or(t, |n| t - period * ((t - n) / period).round()));
        }
        let mean = own.iter().sum::<f64>() / own.len() as f64;
        rows.push((mean, own));
    }
    rows.sort_by(|x, y| x.0.total_cmp(&y.0));
    let small = 1e-6 * period;
    (0..curves.len())
        .map(|section| {
            let mut knots: Vec<(f64, f64)> = rows.iter().map(|r| (r.0, r.1[section])).collect();
            if round {
                // Enough turns either side that the spline's ends, which are
                // not periodic, have no part in the middle one.
                let turns = ROUND_KNOTS.div_ceil(knots.len()) as i32;
                knots = (-turns..=turns)
                    .map(f64::from)
                    .flat_map(|k| {
                        knots
                            .iter()
                            .map(move |x| (x.0 + k * period, x.1 + k * period))
                    })
                    .collect();
            } else {
                // The ends and the corners stay; a coupling at one of them
                // in every section says nothing new.
                let fixed: Vec<f64> = [a, b]
                    .into_iter()
                    .chain(skin.couplings.iter().copied())
                    .collect();
                knots.retain(|x| {
                    !fixed
                        .iter()
                        .any(|f| (x.0 - f).abs() <= small && (x.1 - f).abs() <= small)
                });
                knots.extend(fixed.iter().map(|&f| (f, f)));
                knots.sort_by(|x, y| x.0.total_cmp(&y.0));
            }
            let apart = |w: &[(f64, f64)]| w[1].0 - w[0].0 > small && w[1].1 - w[0].1 > small;
            if !knots.windows(2).all(apart) {
                return Err(SurfError::CouplingOrder { section });
            }
            Ok(Along::through(
                knots.iter().map(|x| x.0).collect(),
                knots.iter().map(|x| x.1).collect(),
                [a, b],
            ))
        })
        .collect()
}
