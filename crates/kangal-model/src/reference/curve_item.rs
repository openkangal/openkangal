// SPDX-License-Identifier: AGPL-3.0-or-later
//! A curve or a chain of curves as one element: length, points at a length,
//! projection.

use super::planes::{angle_on, circle_tangent, turn_into};
use super::EPS;
use glam::DVec3;
use kangal_kernel::curve::{Circle, Curve};
use std::f64::consts::TAU;

/// A curve as the curve modes read it: straight, circular, or a chain of
/// any curves (S1b).
#[derive(Clone, Debug)]
pub(super) enum CurveItem {
    Segment(DVec3, DVec3),
    Arc { circle: Circle, t0: f64, t1: f64 },
    Chain(Vec<kangal_kernel::wireframe::Piece>),
}

/// The pieces of `chain` in order if each starts where the one before
/// ends (one piece always does).
pub(super) fn chained(chain: &[kangal_kernel::wireframe::Piece]) -> bool {
    !chain.is_empty()
        && chain
            .windows(2)
            .all(|w| w[0].0.eval(w[0].1[1]).distance(w[1].0.eval(w[1].1[0])) <= 1e-6)
}

/// The length of a chain and the point at length `s` along it.
pub(super) fn chain_length(chain: &[kangal_kernel::wireframe::Piece]) -> f64 {
    chain
        .iter()
        .map(|(c, r)| kangal_kernel::wireframe::length(c, r[0], r[1]))
        .sum()
}

pub(super) fn chain_at(chain: &[kangal_kernel::wireframe::Piece], s: f64) -> DVec3 {
    let mut left = s;
    for (k, (c, r)) in chain.iter().enumerate() {
        let len = kangal_kernel::wireframe::length(c, r[0], r[1]);
        if left <= len || k + 1 == chain.len() {
            return c.eval(kangal_kernel::wireframe::at_length(
                c,
                r[0],
                r[1],
                left.min(len),
            ));
        }
        left -= len;
    }
    DVec3::ZERO
}

/// The centre of the ellipse a chain of one piece lies on, whichever way the
/// curve is written: the edges of a pad on a sketched ellipse are B-splines.
pub(super) fn ellipse_center(chain: &[kangal_kernel::wireframe::Piece]) -> Option<DVec3> {
    match chain {
        [(Curve::Ellipse(e), _)] => Some(e.center),
        [(Curve::Spline(s), _)] => s.curve.ellipse_center().map(|c| s.lift(c)),
        [(Curve::Bspline(b), _)] => b.ellipse_center(),
        _ => None,
    }
}

/// The parameter of `p` of `circle` when it lies on the arc `t0..t1`.
pub(super) fn turn_within(circle: &Circle, p: DVec3, t0: f64, t1: f64) -> Option<f64> {
    let slack = EPS / circle.radius;
    let t = turn_into(angle_on(circle, p), t0);
    [t, t - TAU]
        .into_iter()
        .find(|t| (t0 - slack..=t1 + slack).contains(t))
        .map(|t| t.clamp(t0, t1))
}

impl CurveItem {
    /// The point of the curve nearest `q` and the unit tangent there;
    /// refused when it falls beyond the curve's ends (or `q` is a circle's
    /// centre, where every point is nearest).
    pub(super) fn project(&self, q: DVec3) -> Result<(DVec3, DVec3), &'static str> {
        if let CurveItem::Chain(chain) = self {
            // The nearest point of any piece and the tangent there.
            let mut best: Option<(f64, DVec3, DVec3)> = None;
            for (c, r) in chain {
                let t = c.project_in(q, r[0], r[1]);
                let p = c.eval(t);
                let d = p.distance(q);
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, p, c.d1(t).normalize_or_zero()));
                }
            }
            let (_, p, tangent) = best.ok_or("err_ref_not_curve")?;
            if tangent == DVec3::ZERO {
                return Err("err_point_off_curve");
            }
            return Ok((p, tangent));
        }
        match *self {
            CurveItem::Segment(a, b) => {
                let d = (b - a).normalize();
                let s = (q - a).dot(d);
                let len = a.distance(b);
                if s < -EPS || s > len + EPS {
                    return Err("err_point_off_curve");
                }
                Ok((a + d * s.clamp(0.0, len), d))
            }
            CurveItem::Arc { circle, t0, t1 } => {
                let n = circle.x.cross(circle.y);
                if (q - circle.center).reject_from_normalized(n).length() <= EPS {
                    return Err("err_point_off_curve");
                }
                let t = turn_within(&circle, q, t0, t1).ok_or("err_point_off_curve")?;
                Ok((circle.eval(t), circle_tangent(&circle, t)))
            }
            CurveItem::Chain(_) => Err("err_ref_not_curve"),
        }
    }

    /// The curve's middle and the unit tangent there.
    pub(super) fn middle(&self) -> (DVec3, DVec3) {
        match *self {
            CurveItem::Segment(a, b) => ((a + b) / 2.0, (b - a).normalize()),
            CurveItem::Arc { circle, t0, t1 } => {
                let t = (t0 + t1) / 2.0;
                (circle.eval(t), circle_tangent(&circle, t))
            }
            CurveItem::Chain(ref chain) => {
                let p = chain_at(chain, chain_length(chain) / 2.0);
                self.project(p).unwrap_or((p, DVec3::X))
            }
        }
    }
}
