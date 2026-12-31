// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat curves wrapped onto a developable surface, and curves on one
//! developed into a plane (docs/design/develop.md).
//!
//! Planes, cylinders, cones, extruded profiles and all others that bend one way
//! only ([`ruled`]) unroll without stretching:
//! lengths and angles stay. [`Rolled`] is that map, laid down by a point of
//! the surface that stays with the origin of the flat side and a direction
//! there that stays with its `x`. [`wrap`] takes curves of a plane onto the
//! surface, [`develop`] curves of the surface into the plane. The two undo
//! each other.

mod chart;
mod crossing;
mod ruled;
pub mod stretch;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_answers;
#[cfg(test)]
mod tests_ruled;

use crate::curve::{Circle, Curve, Line};
use crate::geom::Plane;
use crate::gsd_ops::analysis::curvatures;
use crate::gsd_ops::{fit_between, FIT};
use crate::surface::Surface;
use crate::tol;
use crate::wireframe::Piece;
use chart::Chart;
use glam::{DVec2, DVec3};
use std::fmt;
use std::sync::Arc;

/// Why curves could not be wrapped or developed.
#[derive(Clone, Debug, PartialEq)]
pub enum DevelopError {
    /// The surface bends in two directions: a flat sheet would stretch on it.
    NotDevelopable,
    /// The same of a free-form one: lengths would change by about this share.
    Stretches { share: f64 },
    /// A part of the surface is flat and has no ruling of its own.
    FlatPart,
    /// The rulings of the surface could not be followed all over it.
    Unread,
    /// The point the flat side is laid down by is off the surface, or on the
    /// tip of a cone.
    BadPoint,
    /// The direction is zero or square to the surface there.
    BadDirection,
    /// Curve `piece` strays from the plane (wrap) or the surface (develop) by
    /// `distance`.
    Off { piece: usize, distance: f64 },
    /// Curve `piece` reaches past the end of the surface's profile.
    PastEnd { piece: usize },
    /// Curve `piece` meets the tip of the cone.
    Tip { piece: usize },
    /// No curve was found within the tolerance for `piece`.
    NotFitted { piece: usize },
}

impl fmt::Display for DevelopError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DevelopError::NotDevelopable => write!(
                f,
                "the surface bends in two directions; pick a plane, a cylinder, a cone or an extruded surface"
            ),
            DevelopError::Stretches { share } => {
                write!(f, "the surface would stretch by {} percent", share * 100.0)
            }
            DevelopError::FlatPart => write!(f, "a part of the surface is flat"),
            DevelopError::Unread => write!(f, "the rulings of the surface could not be followed"),
            DevelopError::BadPoint => write!(f, "pick a point on the surface, not a cone's tip"),
            DevelopError::BadDirection => write!(f, "the direction is square to the surface"),
            DevelopError::Off { piece, distance } => {
                write!(f, "curve {piece} lies {distance} off")
            }
            DevelopError::PastEnd { piece } => {
                write!(f, "curve {piece} reaches past the end of the surface")
            }
            DevelopError::Tip { piece } => write!(f, "curve {piece} meets the tip of the cone"),
            DevelopError::NotFitted { piece } => write!(f, "curve {piece} could not be fitted"),
        }
    }
}

impl std::error::Error for DevelopError {}

/// A developable surface laid against a flat sheet.
#[derive(Clone, Debug)]
pub struct Rolled {
    surface: Surface,
    chart: Chart,
    /// The place of the flat origin in the chart, and that of the flat `x`.
    origin: DVec2,
    x: DVec2,
    /// The angle on the surface there: the parameter that is counted round it.
    angle: f64,
    /// Which one that is.
    round: usize,
}

/// Samples along a curve by which its turns are counted.
const TURNS: usize = 256;

impl Rolled {
    /// `surface` laid against a flat sheet: the sheet's origin at `point` of
    /// the surface, its `x` along `direction` (its part in the tangent
    /// plane), its normal along the surface's.
    pub fn new(surface: &Surface, point: DVec3, direction: DVec3) -> Result<Rolled, DevelopError> {
        let chart = Chart::of(surface)?;
        let (uv, foot) = surface.closest(point);
        let at_tip = surface.pole_at(foot, tol::LINEAR).is_some();
        if foot.distance(point) > tol::LINEAR || at_tip {
            return Err(DevelopError::BadPoint);
        }
        let x = (chart.toward(surface, uv, direction))
            .try_normalize()
            .ok_or(DevelopError::BadDirection)?;
        let round = chart.round();
        let origin = chart.flat(uv).ok_or(DevelopError::BadPoint)?;
        Ok(Rolled {
            surface: surface.clone(),
            chart,
            origin,
            x,
            angle: uv[round],
            round,
        })
    }

    /// The parameters on the surface of the flat point `q`; those of an angle
    /// nearest to `near`.
    fn rolled(&self, q: DVec2, near: f64) -> Option<DVec2> {
        self.chart.rolled(self.origin + self.x.rotate(q), near)
    }

    /// The flat point of the surface's parameters `uv`.
    fn flat(&self, uv: DVec2) -> Option<DVec2> {
        let q = self.chart.flat(uv)? - self.origin;
        Some(DVec2::new(self.x.dot(q), self.x.perp_dot(q)))
    }
}

/// The direction of the tangent plane of `surface` at `uv` square to its
/// rulings, the way a parameter grows; where it is flat, that of growing `u`.
pub fn across_rulings(surface: &Surface, uv: DVec2) -> DVec3 {
    let [u, v] = surface.d1(uv).map(DVec3::normalize_or_zero);
    if !matches!(surface, Surface::Sweep(_) | Surface::Bspline(_)) {
        return u;
    }
    let Some(c) = curvatures(surface, uv, surface.normal(uv)) else {
        return u;
    };
    let (way, bend) = match c.min.abs() > c.max.abs() {
        true => (c.min_dir, c.min.abs()),
        false => (c.max_dir, c.max.abs()),
    };
    if bend <= 1e-12 {
        return u;
    }
    let grows = if way.dot(u).abs() > 1e-6 { u } else { v };
    way * way.dot(grows).signum()
}

/// The curves `pieces` of `plane` wrapped onto the surface: the plane's
/// origin on the point it is laid down by, its `x` along the direction there.
/// A line along the rulings stays a line, one square to them on a cylinder
/// becomes its circle; other curves are splines within a tenth of the linear
/// tolerance, on the surface and at the parameters of what they come from.
pub fn wrap(pieces: &[Piece], plane: &Plane, on: &Rolled) -> Result<Vec<Piece>, DevelopError> {
    let mut near = on.angle;
    pieces
        .iter()
        .enumerate()
        .map(|(piece, part)| {
            let normal = plane.normal();
            let off = |p: DVec3| (p - plane.origin).dot(normal).abs();
            stays(part, piece, &off)?;
            let run = Run::new(part);
            let raw = |t: f64| plane.project(run.at(t));
            // The angle along the curve, counted on from piece to piece.
            let mut turns = Vec::with_capacity(TURNS + 1);
            for k in 0..=TURNS {
                let uv = on
                    .rolled(raw(run.param(k)), near)
                    .ok_or_else(|| on.missing(raw(run.param(k)), piece))?;
                near = uv[on.round];
                turns.push(near);
            }
            let uv = |t: f64| on.rolled(raw(t), run.between(&turns, t));
            let at = |t: f64| uv(t).map_or(DVec3::NAN, |uv| on.surface.eval(uv));
            run.fitted(&at, &run.crossings(&on.chart, &uv), piece)
        })
        .collect()
}

/// The curves `pieces` of the surface developed into `plane`: the point the
/// surface is laid down by on the plane's origin, the direction along its
/// `x`.
pub fn develop(pieces: &[Piece], from: &Rolled, plane: &Plane) -> Result<Vec<Piece>, DevelopError> {
    let mut near = from.angle;
    pieces
        .iter()
        .enumerate()
        .map(|(piece, part)| {
            stays(part, piece, &|p| from.surface.distance(p))?;
            let run = Run::new(part);
            let raw = |t: f64| from.surface.project(run.at(t));
            let mut turns = Vec::with_capacity(TURNS + 1);
            for k in 0..=TURNS {
                near = (from.chart).nearest(raw(run.param(k))[from.round], near);
                turns.push(near);
            }
            let uv = |t: f64| {
                let mut uv = raw(t);
                uv[from.round] = (from.chart).nearest(uv[from.round], run.between(&turns, t));
                Some(uv)
            };
            let at = |t: f64| {
                let q = uv(t).and_then(|uv| from.flat(uv));
                q.map_or(DVec3::NAN, |q| plane.origin + plane.x * q.x + plane.y * q.y)
            };
            if from.surface.poles().iter().any(|p| meets(part, p.point)) {
                return Err(DevelopError::Tip { piece });
            }
            run.fitted(&at, &run.crossings(&from.chart, &uv), piece)
        })
        .collect()
}

impl Rolled {
    /// Why the flat point `q` has no place on the surface.
    fn missing(&self, q: DVec2, piece: usize) -> DevelopError {
        let is_cone = matches!(self.chart, Chart::Cone { .. });
        if is_cone && (self.origin + self.x.rotate(q)).length() <= tol::LINEAR {
            DevelopError::Tip { piece }
        } else {
            DevelopError::PastEnd { piece }
        }
    }
}

/// Whether the curve passes through `p`.
fn meets((curve, [a, b]): &Piece, p: DVec3) -> bool {
    let t = curve.project_in(p, a.min(*b), a.max(*b));
    curve.eval(t).distance(p) <= tol::LINEAR
}

/// Refuses a curve farther than the tolerance from where it should lie.
fn stays(part: &Piece, piece: usize, off: &dyn Fn(DVec3) -> f64) -> Result<(), DevelopError> {
    let run = Run::new(part);
    let distance = (0..=TURNS)
        .map(|k| off(run.at(run.param(k))))
        .fold(0.0, f64::max);
    if distance <= tol::LINEAR {
        Ok(())
    } else {
        Err(DevelopError::Off { piece, distance })
    }
}

/// A curve run through from its start to its end.
struct Run<'a> {
    curve: &'a Curve,
    range: [f64; 2],
}

impl<'a> Run<'a> {
    fn new((curve, range): &'a Piece) -> Run<'a> {
        Run {
            curve,
            range: *range,
        }
    }

    /// The share of the run at sample `k`.
    fn param(&self, k: usize) -> f64 {
        k as f64 / TURNS as f64
    }

    fn at(&self, share: f64) -> DVec3 {
        let [a, b] = self.range;
        self.curve.eval(a + (b - a) * share)
    }

    /// The value at `share` between those at the samples.
    fn between(&self, values: &[f64], share: f64) -> f64 {
        let x = share.clamp(0.0, 1.0) * TURNS as f64;
        let k = (x as usize).min(TURNS - 1);
        values[k] + (values[k + 1] - values[k]) * (x - k as f64)
    }

    /// Where the run (with the parameters `uv` it has on the surface) crosses
    /// a knot of the surface: the wrapped curve bends in a jump there.
    fn crossings(&self, chart: &Chart, uv: &dyn Fn(f64) -> Option<DVec2>) -> Vec<f64> {
        let mut out = self.crossings_in(chart, 0, uv);
        out.extend(self.crossings_in(chart, 1, uv));
        out
    }

    fn crossings_in(
        &self,
        chart: &Chart,
        dir: usize,
        uv: &dyn Fn(f64) -> Option<DVec2>,
    ) -> Vec<f64> {
        let u = |t: f64| uv(t).map(|uv| uv[dir]);
        let samples: Vec<(f64, f64)> = (0..=TURNS)
            .filter_map(|k| Some((self.param(k), u(self.param(k))?)))
            .collect();
        let mut out = Vec::new();
        for w in samples.windows(2) {
            let ((t0, u0), (t1, u1)) = (w[0], w[1]);
            for knot in chart.knots_between(dir, u0, u1) {
                let (mut lo, mut hi) = (t0, t1);
                for _ in 0..50 {
                    let middle = 0.5 * (lo + hi);
                    match u(middle) {
                        Some(x) if (x - knot) * (u1 - u0) < 0.0 => lo = middle,
                        _ => hi = middle,
                    }
                }
                out.push(0.5 * (lo + hi));
            }
        }
        out
    }

    /// The curve through `at`: a line or an arc where it is one, else a
    /// spline fitted between the places it `bends` at.
    fn fitted(
        &self,
        at: &dyn Fn(f64) -> DVec3,
        bends: &[f64],
        piece: usize,
    ) -> Result<Piece, DevelopError> {
        if let Some(simple) = line(at).or_else(|| arc(at)) {
            return Ok(simple);
        }
        let mut all = bends.to_vec();
        all.extend(self.own_bends());
        all.sort_by(f64::total_cmp);
        let closed = at(0.0).distance(at(1.0)) <= tol::LINEAR && self.closes_smoothly();
        let fit = fit_between(at, [0.0, 1.0], &all, closed, FIT)
            .ok_or(DevelopError::NotFitted { piece })?;
        Ok((Curve::Bspline(Arc::new(fit)), [0.0, 1.0]))
    }

    /// The shares of the run at which its own curve has a knot.
    fn own_bends(&self) -> Vec<f64> {
        let knots = match self.curve {
            Curve::Bspline(b) => b.breaks(),
            Curve::Spline(s) => s.curve.breaks(),
            _ => Vec::new(),
        };
        let [a, b] = self.range;
        (knots.into_iter().map(|t| (t - a) / (b - a)))
            .filter(|&s| s > 0.0 && s < 1.0)
            .collect()
    }

    /// Whether a closed curve runs on over its start.
    fn closes_smoothly(&self) -> bool {
        let [a, b] = self.range.map(|t| self.curve.d1(t).normalize_or_zero());
        a.dot(b) > 1.0 - tol::PARAM
    }
}

/// Places a simple curve is held against.
const CHECKS: usize = 32;

fn all_near(at: &dyn Fn(f64) -> DVec3, off: impl Fn(DVec3) -> f64) -> bool {
    (0..=CHECKS).all(|k| off(at(k as f64 / CHECKS as f64)) <= 1e-3 * tol::LINEAR)
}

fn line(at: &dyn Fn(f64) -> DVec3) -> Option<Piece> {
    let (a, b) = (at(0.0), at(1.0));
    let length = a.distance(b);
    if !(length > tol::LINEAR) {
        return None;
    }
    let l = Line::through(a, b);
    all_near(at, |p| (p - a).reject_from_normalized(l.dir).length())
        .then_some((Curve::Line(l), [0.0, length]))
}

/// The arc or whole circle through `at`.
fn arc(at: &dyn Fn(f64) -> DVec3) -> Option<Piece> {
    let (a, b, c) = (at(0.0), at(0.3), at(0.6));
    let (ab, ac) = (b - a, c - a);
    let n = ab.cross(ac);
    let normal = n.try_normalize()?;
    let to_centre = (n.cross(ab) * ac.length_squared() + ac.cross(n) * ab.length_squared())
        / (2.0 * n.length_squared());
    let (center, radius) = (a + to_centre, to_centre.length());
    let x = (a - center).try_normalize()?;
    let y = normal.cross(x);
    let on = |p: DVec3| {
        let d = p - center;
        d.dot(normal).abs().max((d.length() - radius).abs())
    };
    if !(radius < tol::MODEL_SIZE) || !all_near(at, on) {
        return None;
    }
    // The turn, added up over short steps.
    let angle = |k: usize| {
        let d = at(k as f64 / CHECKS as f64) - center;
        d.dot(y).atan2(d.dot(x))
    };
    let turn: f64 = (0..CHECKS)
        .map(|k| {
            crate::curve::nearest_periodic(angle(k + 1) - angle(k), 0.0, std::f64::consts::TAU)
        })
        .sum();
    let whole = turn.abs() > std::f64::consts::TAU + tol::PARAM;
    let circle = Circle {
        center,
        x,
        y,
        radius,
    };
    (!whole && turn > 0.0).then_some((Curve::Circle(circle), [0.0, turn]))
}
