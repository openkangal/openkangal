// SPDX-License-Identifier: AGPL-3.0-or-later
//! Swept fillet surfaces that are surfaces of revolution: an arc turned
//! about an axis (docs/design/shell.md §1.5).
//!
//! A fillet along a round edge whose ball comes as near to the axis as its
//! radius (or nearer) lies on a horn or spindle torus. [`Surface::Torus`]
//! holds ring tori only, so such a fillet is a [`SweepSurface`]. Its shape is
//! still known in closed form: [`Revolved`] is that knowledge, found once per
//! surface and used instead of the free-form methods where it answers the
//! same question exactly (coaxial intersections, offsets, mass properties).
//!
//! [`Surface::Torus`]: crate::surface::Surface::Torus

use crate::brep::{Edge, EdgeId, FaceId, Solid};
use crate::curve::{Circle, Curve};
use crate::geom::Frame;
use crate::surface::{Surface, Torus};
use crate::sweep::SweepSurface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

/// How far the surface may lie from its closed form (mm): well within the
/// modelling tolerance, as a fitted offset.
const FIT: f64 = 0.1 * tol::LINEAR;

/// The closed form of a sweep that is an arc turned about an axis.
#[derive(Clone, Copy, Debug)]
pub struct Revolved {
    /// The torus the surface lies on; `minor` may reach or exceed `major`
    /// (a horn or spindle torus), and the tube's centre may lie past the
    /// axis (`major` negative), so it is no valid surface of a face. The
    /// part of it the sweep covers stays clear of the axis.
    pub torus: Torus,
    /// The angles about the tube (`Torus`'s `v`) of the sweep's `v = 0` and
    /// `v = 1`, the second within half a turn of the first.
    pub tube: [f64; 2],
    /// The sweep's normal points away from the centre of the tube.
    pub outward: bool,
}

impl Revolved {
    /// The closed form of `s`, when it has one.
    pub(crate) fn of(s: &SweepSurface) -> Option<Revolved> {
        if !s.joints().is_empty() {
            return None;
        }
        // The axis from the circle a point of the section runs on.
        let period = s.period();
        let [a, b, c] = [0.0, 1.0, 2.0].map(|k| s.eval(DVec2::new(period * k / 3.0, 0.5)));
        let (ab, ac) = (b - a, c - a);
        let n = ab.cross(ac);
        let n2 = n.length_squared();
        if n2 <= tol::LINEAR * tol::LINEAR {
            return None;
        }
        let origin = a
            + (n.cross(ab) * ac.length_squared() + ac.cross(n) * ab.length_squared()) / (2.0 * n2);
        let z = n / n2.sqrt();
        // The section at u = 0 as a circle in the half-plane (rho, h).
        let flat = |p: DVec3| {
            let d = p - origin;
            let h = d.dot(z);
            DVec2::new((d - z * h).length(), h)
        };
        let [p, q, r] = [0.0, 0.5, 1.0].map(|v| flat(s.eval(DVec2::new(0.0, v))));
        let (pq, pr) = (q - p, r - p);
        let cross = pq.perp_dot(pr);
        if cross.abs() <= 1e-9 * pq.length() * pr.length() {
            return None;
        }
        let centre = p + DVec2::new(
            pr.y * pq.length_squared() - pq.y * pr.length_squared(),
            pq.x * pr.length_squared() - pr.x * pq.length_squared(),
        ) / (2.0 * cross);
        let minor = centre.distance(p);
        if !(centre.is_finite() && minor.is_finite()) {
            return None;
        }
        let x = (a - origin - z * (a - origin).dot(z)).normalize();
        let torus = Torus {
            frame: Frame {
                origin: origin + z * centre.y,
                x,
                y: z.cross(x),
                z,
            },
            major: centre.x,
            minor,
        };
        let angle = |p: DVec2| (p.y - centre.y).atan2(p.x - centre.x);
        let v0 = angle(p);
        let near = |v: f64| v0 + (v - v0 + PI).rem_euclid(TAU) - PI;
        let tube = [v0, near(angle(r))];
        let mid = DVec2::new(0.0, 0.5);
        let from = s.eval(mid) - (torus.frame.origin + x * centre.x);
        let out = Revolved {
            torus,
            tube,
            outward: s.normal(mid).dot(from) > 0.0,
        };
        out.holds(s, &near).then_some(out)
    }

    /// Whether the whole surface lies on the closed form: points four per
    /// knot span along and at eighths across, each section turned further
    /// about the axis than the one before.
    fn holds(&self, s: &SweepSurface, near: &dyn Fn(f64) -> f64) -> bool {
        let t = &self.torus;
        let (lo, hi) = (
            self.tube[0].min(self.tube[1]) - 1e-6,
            self.tube[0].max(self.tube[1]) + 1e-6,
        );
        let breaks = s.breaks_in(0.0, s.period());
        let mut turned = 0.0;
        let mut last = 0.0;
        for w in breaks.windows(2) {
            for k in 0..4 {
                let u = w[0] + (w[1] - w[0]) * k as f64 / 4.0;
                for j in 0..=8 {
                    let l = t.frame.to_local(s.eval(DVec2::new(u, j as f64 / 8.0)));
                    let rho = l.x.hypot(l.y);
                    let v = near(l.z.atan2(rho - t.major));
                    if ((rho - t.major).hypot(l.z) - t.minor).abs() > FIT
                        || rho <= 1e3 * tol::LINEAR
                        || !(lo..=hi).contains(&v)
                    {
                        return false;
                    }
                    if j == 4 {
                        let a = l.y.atan2(l.x);
                        let step = (a - last + PI).rem_euclid(TAU) - PI;
                        if step < -1e-9 {
                            return false;
                        }
                        turned += step;
                        last = a;
                    }
                }
            }
        }
        turned > PI && turned < TAU
    }
}

/// The offset of a revolved sweep.
pub enum Offset {
    To(SweepSurface),
    /// The arc of this radius shrinks to nothing.
    Vanishes(f64),
}

/// `s` moved by `d` along its normal: the concentric arc turned about the
/// same axis, with the parameters of `s`. `None` when `s` is no surface of
/// revolution, or the moved surface would come to its axis.
pub fn offset(s: &SweepSurface, d: f64) -> Option<Offset> {
    let r = s.revolved()?;
    let minor = r.torus.minor;
    let moved = minor + if r.outward { d } else { -d };
    if moved <= 10.0 * tol::LINEAR {
        return Some(Offset::Vanishes(minor));
    }
    // The centre of the arc in every section, from its three control points
    // (in their plane with constant coefficients): the sections all turn
    // about one axis, so the coefficients of one hold for all.
    let [x0, m, x2] = s.section(0.0);
    let centre = r.torus.frame.origin
        + (x0 - r.torus.frame.origin)
            .reject_from_normalized(r.torus.frame.z)
            .normalize()
            * r.torus.major;
    let (e, f, g) = (m - x0, x2 - x0, centre - x0);
    let (ee, ef, ff) = (e.dot(e), e.dot(f), f.dot(f));
    let det = ee * ff - ef * ef;
    if det <= 1e-12 * ee * ff {
        return None;
    }
    let b = (g.dot(e) * ff - g.dot(f) * ef) / det;
    let c = (g.dot(f) * ee - g.dot(e) * ef) / det;
    let share = [1.0 - b - c, b, c];
    let out = s.scaled_sections(share, moved / minor);
    let closed = out.revolved()?;
    let fits = (closed.torus.minor - moved).abs() <= FIT
        && (closed.torus.major - r.torus.major).abs() <= FIT;
    fits.then_some(Offset::To(out))
}

/// The boundary rows of the swept face `f` of `s` made circles when the
/// face is an arc turned about an axis: the rows are splines of hundreds of
/// spans, and every face beside the round would be sampled, intersected and
/// measured along them. Vertices stay where they are.
pub fn rim_circles(s: &mut Solid, f: FaceId) {
    let Surface::Sweep(x) = &s.faces[f].surface else {
        return;
    };
    let Some(r) = x.revolved() else {
        return;
    };
    let axis = r.torus.frame;
    let rims: Vec<EdgeId> = s.faces[f].loops.iter().flatten().map(|c| c.edge).collect();
    for e in rims {
        let edge = &s.edges[e];
        let ends = [s.vertices[edge.start], s.vertices[edge.end]];
        if edge.seam {
            continue;
        }
        if let Some((c, turn)) = as_circle(edge, ends, &axis) {
            let edge = &mut s.edges[e];
            edge.curve = Curve::Circle(c);
            (edge.t0, edge.t1) = (0.0, turn);
        }
    }
}

/// The circle about `axis` that the spline edge between `ends` runs on, from
/// its start in its direction, and the angle it covers.
fn as_circle(edge: &Edge, ends: [DVec3; 2], axis: &Frame) -> Option<(Circle, f64)> {
    let Curve::Bspline(b) = &edge.curve else {
        return None;
    };
    let h = axis.to_local(ends[0]).z;
    let center = axis.origin + axis.z * h;
    let radius = ends[0].distance(center);
    if radius <= 1e3 * tol::LINEAR {
        return None;
    }
    let x = (ends[0] - center) / radius;
    let side = axis.z.cross(x).dot(edge.curve.d1(edge.t0));
    let y = axis.z.cross(x) * side.signum();
    let on = |p: DVec3| {
        let l = axis.to_local(p);
        (l.x.hypot(l.y) - radius).hypot(l.z - h) <= FIT
    };
    if !on(ends[1]) {
        return None;
    }
    let mut ts = vec![edge.t0];
    ts.extend(
        b.breaks()
            .into_iter()
            .filter(|&t| t > edge.t0 && t < edge.t1),
    );
    ts.push(edge.t1);
    let mut turn = 0.0;
    let mut last = 0.0;
    for w in ts.windows(2) {
        for k in 1..=4 {
            let p = edge.eval(w[0] + (w[1] - w[0]) * k as f64 / 4.0);
            let a = (p - center).dot(y).atan2((p - center).dot(x));
            let step = (a - last + PI).rem_euclid(TAU) - PI;
            if !on(p) || step < 0.0 {
                return None;
            }
            turn += step;
            last = a;
        }
    }
    let turn = if edge.start == edge.end { TAU } else { turn };
    let c = Circle {
        center,
        x,
        y,
        radius,
    };
    (turn <= TAU && c.eval(turn).distance(ends[1]) <= FIT).then_some((c, turn))
}

#[cfg(test)]
#[path = "revolved_sweep_tests.rs"]
mod tests;
