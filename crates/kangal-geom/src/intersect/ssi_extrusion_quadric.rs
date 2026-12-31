// SPDX-License-Identifier: AGPL-3.0-or-later
//! An extruded spline against a cylinder, a cone or a sphere in any
//! position: the intersection solved along the spline's parameter
//! (docs/design/intersections.md §5, "Extrusion against a quadric").
//!
//! The extrusion is `E(t, h) = P(t) + h·Z` and the other surface a quadric
//! `Q(x) = (x − o)ᵀM(x − o) + 2kᵀ(x − o) + c`. Along the ruling at `t`,
//! `Q(P(t) + h·Z) = α·h² + 2β(t)·h + γ(t)` with `α = ZᵀMZ` the same for
//! every ruling, so each ruling meets the quadric where that quadratic
//! vanishes: two roots where `D(t) = β² − αγ > 0`, none where `D < 0`. The
//! curve is the two root branches over every interval where `D ≥ 0`; they
//! join at the folds `D = 0` (where the ruling touches the quadric), so an
//! interval between two folds is one closed loop. Every point is solved in
//! closed form on its ruling (no marching, no projection onto the spline),
//! and the result is a [`MarchedCurve`] like the general method's, its
//! skeleton spaced by the same rules (turn and sagitta).
//!
//! Anything this does not decide with certainty goes to the general method
//! (the caller's `None`): a ruling nearly along a generator of the quadric
//! (`α ≈ 0`), a tangency where two branches meet (`D` touching 0 without a
//! fold), a branch reaching a cone's other nappe or its apex.

use super::marched::{End, MarchedCurve};
use super::{Aabb, Contact, IsectCurve, IsectGeom, SurfaceSurface};
use crate::spline::PlanarSpline;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;

/// Samples of the spline's parameter per span of its turning samples (the
/// sign of `D` between them is checked by these).
const PER_SPAN: usize = 8;
/// Deepest bisection of one skeleton chord.
const MAX_DEPTH: u32 = 30;
/// Largest turn of the curve over one chord (as the tracer's step).
const MAX_TURN: f64 = 0.1;

/// The quadric of a cylinder, cone or sphere.
struct Quadric {
    o: DVec3,
    /// `M = I − m·zzᵀ` (cylinder `m = 1`, cone `1 + tan²`, sphere `0`).
    z: DVec3,
    m: f64,
    k: DVec3,
    c: f64,
    /// Cone: the radius at a point must not be negative (other nappe).
    cone: Option<(f64, f64)>,
}

impl Quadric {
    fn of(s: &Surface) -> Option<Quadric> {
        match s {
            Surface::Cylinder(k) => Some(Quadric {
                o: k.frame.origin,
                z: k.frame.z,
                m: 1.0,
                k: DVec3::ZERO,
                c: -k.radius * k.radius,
                cone: None,
            }),
            Surface::Sphere(k) => Some(Quadric {
                o: k.frame.origin,
                z: k.frame.z,
                m: 0.0,
                k: DVec3::ZERO,
                c: -k.radius * k.radius,
                cone: None,
            }),
            Surface::Cone(k) => {
                let tan = k.half_angle.tan();
                Some(Quadric {
                    o: k.frame.origin,
                    z: k.frame.z,
                    m: 1.0 + tan * tan,
                    k: -k.radius * tan * k.frame.z,
                    c: -k.radius * k.radius,
                    cone: Some((k.radius, tan)),
                })
            }
            _ => None,
        }
    }

    /// `M·v`.
    fn apply(&self, v: DVec3) -> DVec3 {
        v - self.z * (self.m * self.z.dot(v))
    }

    /// The coefficients `(α, β, γ)` along the ruling `d + h·Z` (`d` from
    /// the quadric's origin).
    fn along(&self, d: DVec3, zz: DVec3) -> (f64, f64, f64) {
        let mz = self.apply(zz);
        (
            zz.dot(mz),
            d.dot(mz) + self.k.dot(zz),
            d.dot(self.apply(d)) + 2.0 * self.k.dot(d) + self.c,
        )
    }

    /// A cone's apex.
    fn apex(&self) -> Option<DVec3> {
        self.cone
            .filter(|&(_, tan)| tan != 0.0)
            .map(|(r, tan)| self.o - self.z * (r / tan))
    }

    /// Whether the point (from the origin) lies on the cone's own nappe.
    fn own_nappe(&self, d: DVec3) -> bool {
        match self.cone {
            Some((r, tan)) => r + d.dot(self.z) * tan >= 0.0,
            None => true,
        }
    }
}

/// The intersection of the extrusion `ex` (the surface `a` or `b`) with
/// the other one, a cylinder, cone or sphere, in `region`; `None` when the
/// other surface is not such a quadric or the case is left to the general
/// method (module documentation).
pub(crate) fn extrusion_quadric(a: &Surface, b: &Surface, region: &Aabb) -> Option<SurfaceSurface> {
    let (ex, other) = match (a, b) {
        (Surface::Extrusion(x), o) => (x, o),
        (o, Surface::Extrusion(x)) => (x, o),
        _ => return None,
    };
    let q = Quadric::of(other)?;
    let z = ex.frame.z;
    let (alpha, _, _) = q.along(DVec3::ZERO, z);
    // Nearly along a generator of the quadric: one root running away.
    if alpha.abs() <= 1e-6 {
        return None;
    }
    let solver = Solver {
        ex,
        q: &q,
        z,
        alpha,
    };
    let [t0, t1] = ex.domain();
    let periodic = ex.period().is_some();
    // Samples of D: the spline's own turning samples, each span cut again.
    let base = ex.sample_params(t0, t1, 64);
    let mut ts = Vec::with_capacity(base.len() * PER_SPAN);
    for w in base.windows(2) {
        for k in 0..PER_SPAN {
            ts.push(w[0] + (w[1] - w[0]) * k as f64 / PER_SPAN as f64);
        }
    }
    ts.push(t1);
    let ds: Vec<f64> = ts.iter().map(|&t| solver.disc(t)).collect();
    // A local extremum of D near 0 without a sign change around it: a small
    // loop between samples, or a tangency. Decide it or leave the case.
    for i in 1..ts.len() - 1 {
        let (l, m, r) = (ds[i - 1], ds[i], ds[i + 1]);
        let min = m <= l && m <= r && m > 0.0;
        let max = m >= l && m >= r && m < 0.0;
        if !(min || max) {
            continue;
        }
        let scale = l.abs().max(r.abs());
        if m.abs() > 0.25 * scale {
            continue;
        }
        let f = |t: f64| if min { solver.disc(t) } else { -solver.disc(t) };
        let (tm, fm) = super::poly::golden_min(f, ts[i - 1], ts[i + 1], 80);
        if fm <= solver.disc_tol(tm) {
            // D crosses or touches 0 between samples: two folds or a
            // tangency of the surfaces.
            return None;
        }
    }
    // Intervals of D ≥ 0 with their folds.
    let mut runs: Vec<Run> = Vec::new();
    let mut cur: Option<Run> = None;
    for i in 0..ts.len() {
        let on = ds[i] >= 0.0;
        if on {
            if let Some(r) = cur.as_mut() {
                r.inner.push(ts[i]);
            } else {
                let fold = i > 0;
                cur = Some(Run {
                    a: if fold {
                        solver.fold(ts[i - 1], ts[i])
                    } else {
                        ts[0]
                    },
                    b: t1,
                    fold_a: fold,
                    fold_b: false,
                    inner: vec![ts[i]],
                });
            }
        } else if let Some(mut r) = cur.take() {
            r.b = solver.fold(ts[i - 1], ts[i]);
            r.fold_b = true;
            runs.push(r);
        }
    }
    runs.extend(cur.take());
    // A periodic spline: the runs on both sides of the seam are one.
    let period = t1 - t0;
    if periodic && runs.len() >= 2 && !runs[0].fold_a && !runs[runs.len() - 1].fold_b {
        let first = runs.remove(0);
        let last = runs.last_mut().unwrap();
        last.inner.extend(first.inner.iter().map(|t| t + period));
        last.b = first.b + period;
        last.fold_b = first.fold_b;
    }
    for r in &mut runs {
        let (a, b) = (r.a, r.b);
        r.inner.retain(|&t| t > a && t < b);
        r.inner.dedup();
        if r.inner.is_empty() {
            r.inner.push(0.5 * (a + b));
        }
    }
    // Every run as one or two paths over the branches.
    let mut paths: Vec<(Vec<(f64, Branch)>, bool)> = Vec::new();
    for r in &runs {
        let mid: Vec<f64> = r.inner.clone();
        let along = |br: Branch| -> Vec<(f64, Branch)> {
            let mut v = vec![(r.a, if r.fold_a { Branch::Fold } else { br })];
            v.extend(mid.iter().map(|&t| (t, br)));
            v.push((r.b, if r.fold_b { Branch::Fold } else { br }));
            v
        };
        let up = along(Branch::Plus);
        let mut down = along(Branch::Minus);
        down.reverse();
        let whole = periodic && !r.fold_a && !r.fold_b;
        match (r.fold_a, r.fold_b) {
            // Up one branch, back along the other: a loop if both ends
            // are folds.
            (_, true) => {
                let closed = r.fold_a;
                let mut p = up;
                p.extend(down.into_iter().skip(1));
                paths.push((p, closed));
            }
            (true, false) => {
                let mut p = down;
                p.extend(up.into_iter().skip(1));
                paths.push((p, false));
            }
            (false, false) => {
                paths.push((up, whole));
                paths.push((down, whole));
            }
        }
    }
    // Points, refined between, cut at the region.
    let diag = region.diagonal().max(tol::LINEAR);
    let margin = 1e-3 * diag.max(1.0);
    let inside = |p: DVec3| region.contains(p, margin);
    let mut curves = Vec::new();
    for (path, closed) in paths {
        let mut pts: Vec<(f64, Branch, DVec3)> = Vec::new();
        for w in path.windows(2) {
            let (ta, ba) = w[0];
            let (tb, bb) = w[1];
            let pa = solver.point(ta, ba)?;
            let pb = solver.point(tb, bb)?;
            if pts.is_empty() {
                pts.push((ta, ba, pa));
            }
            let br = if bb == Branch::Fold { ba } else { bb };
            solver.fill((ta, pa), (tb, bb, pb), br, diag / 16.0, 0, &mut pts)?;
        }
        if closed {
            // The loop ends where it starts (the same fold point).
            let first = pts[0].2;
            if let Some(last) = pts.last_mut() {
                last.2 = first;
            }
        }
        if pts.len() < 2 {
            continue;
        }
        // A cone: the quadric is both nappes; within the region every
        // point must be on the cone's own, and away from its apex (a
        // junction there).
        if pts.iter().any(|p| inside(p.2) && !q.own_nappe(p.2 - q.o)) {
            return None;
        }
        if let Some(apex) = q.apex() {
            if inside(apex) && pts.iter().any(|p| p.2.distance(apex) <= 1e3 * tol::LINEAR) {
                return None;
            }
        }
        if pts.iter().all(|p| inside(p.2)) {
            let points: Vec<DVec3> = pts.iter().map(|p| p.2).collect();
            let end = if closed { End::Closed } else { End::Region };
            curves.push(MarchedCurve::from_points(a, b, points, end, end));
            continue;
        }
        // The pieces inside the region, cut exactly at its box.
        let mut pieces: Vec<Vec<DVec3>> = Vec::new();
        let mut cur: Vec<DVec3> = Vec::new();
        for i in 0..pts.len() {
            let (t, br, p) = pts[i];
            if inside(p) {
                if cur.is_empty() && i > 0 {
                    let (tp, bp, _) = pts[i - 1];
                    cur.push(solver.cut((tp, bp), (t, br), &inside, false)?);
                }
                cur.push(p);
            } else if !cur.is_empty() {
                let (tp, bp, _) = pts[i - 1];
                cur.push(solver.cut((tp, bp), (t, br), &inside, true)?);
                pieces.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            pieces.push(cur);
        }
        // A loop starting inside: its first and last pieces are one.
        if closed && pieces.len() >= 2 && inside(pts[0].2) {
            let first = pieces.remove(0);
            pieces.last_mut().unwrap().extend(first.into_iter().skip(1));
        }
        for r in pieces {
            if r.len() >= 2 {
                curves.push(MarchedCurve::from_points(a, b, r, End::Region, End::Region));
            }
        }
    }
    let curves = curves
        .into_iter()
        .filter(|m| m.range()[1] > tol::LINEAR)
        .map(|m| IsectCurve {
            geom: IsectGeom::Marched(Box::new(m)),
            contact: Contact::Transversal,
        })
        .collect();
    Some(SurfaceSurface::Curves {
        curves,
        points: Vec::new(),
    })
}

/// The root on a ruling: with `+√D`, with `−√D`, or the double root at a
/// fold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Branch {
    Plus,
    Minus,
    Fold,
}

/// An interval of the spline's parameter where `D ≥ 0`: its ends (folds or
/// the domain's ends) and the samples inside.
struct Run {
    a: f64,
    b: f64,
    fold_a: bool,
    fold_b: bool,
    inner: Vec<f64>,
}

struct Solver<'a> {
    ex: &'a PlanarSpline,
    q: &'a Quadric,
    z: DVec3,
    alpha: f64,
}

impl Solver<'_> {
    fn coeffs(&self, t: f64) -> (DVec3, f64, f64) {
        let d = self.ex.eval(self.ex.curve.normalize(t)) - self.q.o;
        let (_, beta, gamma) = self.q.along(d, self.z);
        (d, beta, gamma)
    }

    fn disc(&self, t: f64) -> f64 {
        let (_, beta, gamma) = self.coeffs(t);
        beta * beta - self.alpha * gamma
    }

    /// Below this `D` is zero within rounding at `t`.
    fn disc_tol(&self, t: f64) -> f64 {
        let (_, beta, gamma) = self.coeffs(t);
        1e-12 * (beta * beta).max((self.alpha * gamma).abs()).max(1e-300)
    }

    /// The fold between `lo` and `hi` (`D` of opposite signs there): the
    /// parameter, to rounding, on the side where `D ≥ 0`.
    fn fold(&self, lo: f64, hi: f64) -> f64 {
        let (mut a, mut b) = (lo, hi);
        let pos_a = self.disc(a) >= 0.0;
        for _ in 0..200 {
            let m = 0.5 * (a + b);
            if m <= a.min(b) || m >= a.max(b) {
                break;
            }
            if (self.disc(m) >= 0.0) == pos_a {
                a = m;
            } else {
                b = m;
            }
        }
        if pos_a {
            a
        } else {
            b
        }
    }

    /// The point of `branch` on the ruling at `t`.
    fn point(&self, t: f64, branch: Branch) -> Option<DVec3> {
        let (d, beta, gamma) = self.coeffs(t);
        let disc = beta * beta - self.alpha * gamma;
        let root = if branch == Branch::Fold || disc <= 0.0 {
            // At a fold, or `D` below 0 by rounding next to one.
            if disc < -1e-9 * (beta * beta).max((self.alpha * gamma).abs()) {
                return None;
            }
            -beta / self.alpha
        } else {
            let sign = if branch == Branch::Plus { 1.0 } else { -1.0 };
            let s = sign * disc.sqrt();
            // The root without cancellation directly, the other by Vieta.
            if (beta >= 0.0) != (sign > 0.0) {
                (-beta + s) / self.alpha
            } else {
                let far = -beta - s;
                if far == 0.0 {
                    (-beta + s) / self.alpha
                } else {
                    gamma / far
                }
            }
        };
        let p = self.q.o + d + self.z * root;
        p.is_finite().then_some(p)
    }

    /// Skeleton points after `start` up to `end` along `branch`, bisected
    /// until each chord turns little (its sagitta) and is at most
    /// `max_len` long.
    #[allow(clippy::too_many_arguments)]
    fn fill(
        &self,
        start: (f64, DVec3),
        end: (f64, Branch, DVec3),
        branch: Branch,
        max_len: f64,
        depth: u32,
        out: &mut Vec<(f64, Branch, DVec3)>,
    ) -> Option<()> {
        let ((ta, pa), (tb, bb, pb)) = (start, end);
        if ta == tb {
            // The two branches at one fold: the same point.
            return Some(());
        }
        let tm = 0.5 * (ta + tb);
        let pm = self.point(tm, branch)?;
        let chord = pb - pa;
        let len = chord.length();
        let off = if len > 0.0 {
            (pm - pa).reject_from(chord).length()
        } else {
            pm.distance(pa)
        };
        // A sagitta of len·turn/8 for a chord turning by `turn`.
        let split = off > 0.125 * MAX_TURN * len + 0.01 * tol::LINEAR || len > max_len;
        if !split {
            out.push((tb, bb, pb));
            return Some(());
        }
        if depth >= MAX_DEPTH {
            return None;
        }
        self.fill((ta, pa), (tm, branch, pm), branch, max_len, depth + 1, out)?;
        self.fill((tm, pm), (tb, bb, pb), branch, max_len, depth + 1, out)
    }

    /// The point where the curve leaves (`leaving`) or enters the region
    /// between two skeleton points.
    fn cut(
        &self,
        a: (f64, Branch),
        b: (f64, Branch),
        inside: &dyn Fn(DVec3) -> bool,
        leaving: bool,
    ) -> Option<DVec3> {
        let branch = if b.1 == Branch::Fold { a.1 } else { b.1 };
        let at = |t: f64| {
            if t == a.0 {
                self.point(t, a.1)
            } else if t == b.0 {
                self.point(t, b.1)
            } else {
                self.point(t, branch)
            }
        };
        // `lo` on the inside, `hi` outside.
        let (mut lo, mut hi) = if leaving { (a.0, b.0) } else { (b.0, a.0) };
        for _ in 0..60 {
            let m = 0.5 * (lo + hi);
            if inside(at(m)?) {
                lo = m;
            } else {
                hi = m;
            }
        }
        at(lo)
    }
}

#[cfg(test)]
#[path = "ssi_extrusion_quadric_tests.rs"]
mod tests;
