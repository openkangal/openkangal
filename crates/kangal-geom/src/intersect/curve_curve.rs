// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve / curve intersection (docs/design/intersections.md §3).
//!
//! - **Same carrier** (collinear lines, the same circle or ellipse): the
//!   overlap intervals with the exact parameter map `tb = ±ta + offset`.
//! - **Line / line**: closest approach in closed form.
//! - **Anything / conic B**: a point within `LINEAR` of B is within `LINEAR`
//!   of B's plane *and* of the right cylinder over B (circular or elliptic).
//!   So contacts are found with the curve / surface machinery: when A lies in
//!   B's plane, as A ∩ cylinder(B) (crossing / touching classified there);
//!   otherwise, inside the bands of A ∩ plane(B), by minimising the true
//!   distance to B. No contact can be missed because both band sets are
//!   complete.

use super::curve_surface::{
    bounded_contacts, check_range, coincident_on, contacts, line_model_range, speed_bound_in,
    validate_curve, RawHit,
};
use super::implicit::Implicit;
use super::poly::{bisect, golden_min};
use super::{Contact, CurveCurveHit, CurveCurveResult, IsectError, Overlap};
use crate::curve::{Curve, Line};
use crate::geom::{Frame, Plane};
use crate::surface::{Cylinder, Surface};
use crate::tol;
use std::f64::consts::TAU;

/// Below this sine of the angle between their tangents, two space curves
/// meeting at a point are reported `Tangent`.
const TANGENT_SIN: f64 = 1e-6;

/// All intersections of the whole curves (lines within the model space;
/// periodic parameters in `[0, 2π)`).
pub fn curve_curve(a: &Curve, b: &Curve) -> Result<CurveCurveResult, IsectError> {
    validate_curve(a)?;
    validate_curve(b)?;
    let (ra, rb) = (full_range(a), full_range(b));
    let mut r = compute(a, ra, b, rb, false);
    for h in &mut r.hits {
        h.ta = wrap(a, h.ta);
        h.tb = wrap(b, h.tb);
    }
    Ok(r)
}

/// Intersections of `a` on `[ra[0], ra[1]]` with `b` on `[rb[0], rb[1]]`
/// (edges). Contacts within `LINEAR` of a range end are moved onto it.
pub fn curve_curve_in(
    a: &Curve,
    ra: [f64; 2],
    b: &Curve,
    rb: [f64; 2],
) -> Result<CurveCurveResult, IsectError> {
    validate_curve(a)?;
    validate_curve(b)?;
    check_range(a, ra[0], ra[1])?;
    check_range(b, rb[0], rb[1])?;
    Ok(compute(a, ra, b, rb, true))
}

fn full_range(c: &Curve) -> [f64; 2] {
    line_model_range(c)
}

fn wrap(c: &Curve, t: f64) -> f64 {
    match c.period() {
        Some(p) => {
            let w = t.rem_euclid(p);
            if w >= p {
                0.0
            } else {
                w
            }
        }
        None => t,
    }
}

fn compute(a: &Curve, ra: [f64; 2], b: &Curve, rb: [f64; 2], bounded: bool) -> CurveCurveResult {
    if let Some(r) = same_carrier(a, ra, b, rb) {
        return r;
    }
    let raw = match (a, b) {
        (Curve::Line(la), Curve::Line(lb)) => line_line(la, lb),
        (Curve::Intersection(_), _)
        | (_, Curve::Intersection(_))
        | (Curve::Spline(_) | Curve::Bspline(_), _)
        | (_, Curve::Spline(_) | Curve::Bspline(_)) => numeric(a, ra, b, rb),
        (_, Curve::Circle(_) | Curve::Ellipse(_)) => against_conic(a, ra, b, bounded),
        _ => against_conic(b, rb, a, bounded)
            .into_iter()
            .map(|h| Raw {
                ta: h.tb,
                tb: h.ta,
                band_a: h.band_b,
                band_b: h.band_a,
                ..h
            })
            .collect(),
    };
    let mut hits: Vec<CurveCurveHit> = Vec::new();
    for h in raw {
        let Some((ta, band_a)) = fit(a, h.ta, h.band_a, ra) else {
            continue;
        };
        let Some((tb, _)) = fit(b, h.tb, h.band_b, rb) else {
            continue;
        };
        let (pa, pb) = (a.eval(ta), b.eval(tb));
        if pa.distance(pb) > 2.0 * tol::LINEAR {
            // Clamping into both ranges moved the ends apart: the contact is
            // outside one of the edges.
            continue;
        }
        if hits
            .iter()
            .any(|o| o.point.distance(0.5 * (pa + pb)) <= tol::LINEAR)
        {
            continue;
        }
        hits.push(CurveCurveHit {
            ta,
            tb,
            point: 0.5 * (pa + pb),
            contact: h.contact,
            band_a,
        });
    }
    hits.sort_by(|x, y| x.ta.total_cmp(&y.ta));
    CurveCurveResult {
        hits,
        overlaps: Vec::new(),
    }
}

/// A contact on both curves before range filtering.
#[derive(Clone, Copy, Debug)]
struct Raw {
    ta: f64,
    tb: f64,
    band_a: [f64; 2],
    band_b: [f64; 2],
    contact: Contact,
}

/// Bring a contact into the range `r` of curve `c`: `None` when its band
/// does not reach the range. Within `LINEAR` of an end the parameter becomes
/// the end.
fn fit(c: &Curve, t: f64, band: [f64; 2], r: [f64; 2]) -> Option<(f64, [f64; 2])> {
    let shifts: &[f64] = match c.period() {
        Some(p) => &[0.0, p, -p, 2.0 * p, -2.0 * p][..],
        None => &[0.0][..],
    };
    let base = match c.period() {
        Some(p) => r[0] + (t - r[0]).rem_euclid(p) - t,
        None => 0.0,
    };
    for &s in shifts {
        let off = base + s;
        let (tt, bl, bh) = (t + off, band[0] + off, band[1] + off);
        if bh < r[0] || bl > r[1] {
            continue;
        }
        let mut tt = tt.clamp(r[0], r[1]);
        let p = c.eval(tt);
        if p.distance(c.eval(r[0])) <= tol::LINEAR {
            tt = r[0];
        } else if p.distance(c.eval(r[1])) <= tol::LINEAR {
            tt = r[1];
        }
        return Some((tt, [bl.max(r[0]), bh.min(r[1])]));
    }
    None
}

fn line_line(a: &Line, b: &Line) -> Vec<Raw> {
    let d = b.origin - a.origin;
    let c = a.dir.dot(b.dir);
    let s2 = (1.0 - c * c).max(0.0);
    if s2.sqrt() <= tol::ANGULAR {
        // Parallel and (same_carrier said) apart.
        return Vec::new();
    }
    let ta = (d.dot(a.dir) - c * d.dot(b.dir)) / s2;
    let tb = (c * d.dot(a.dir) - d.dot(b.dir)) / s2;
    let gap = a.eval(ta).distance(b.eval(tb));
    if gap > tol::LINEAR {
        return Vec::new();
    }
    // The distance grows like |sin θ|·s away from the closest points.
    let half = (tol::LINEAR * tol::LINEAR - gap * gap).max(0.0).sqrt() / s2.sqrt();
    let contact = if s2.sqrt() <= TANGENT_SIN {
        Contact::Tangent
    } else {
        Contact::Transversal
    };
    vec![Raw {
        ta,
        tb,
        band_a: [ta - half, ta + half],
        band_b: [tb - half, tb + half],
        contact,
    }]
}

/// Contacts of two curves of which at least one is an intersection curve or
/// a spline (no algebraic form of low degree): that curve is sampled densely
/// (finer than its skeleton and than its surfaces' radii, or than the radii
/// of curvature of both curves for a spline), the distance to the
/// other curve's range is minimised around every sample minimum, and a
/// minimum within `LINEAR` is a contact. A stretch within `LINEAR` (the
/// curves share a piece) gives contacts at its two ends.
fn numeric(a: &Curve, ra: [f64; 2], b: &Curve, rb: [f64; 2]) -> Vec<Raw> {
    let sampled = |c: &Curve| matches!(c, Curve::Spline(_) | Curve::Bspline(_));
    let swap = a.marched().is_none() && (b.marched().is_some() || !sampled(a));
    let (x, rx, y, ry) = if swap { (b, rb, a, ra) } else { (a, ra, b, rb) };
    let [lo, hi] = rx;
    let ts = match x {
        Curve::Intersection(m) => super::sampled::marched_samples(m, lo, hi),
        Curve::Spline(s) => spline_samples(s, lo, hi, y),
        Curve::Bspline(s) => bspline_samples(s, lo, hi, y),
        _ => return Vec::new(),
    };
    let ty = |t: f64| y.project_in(x.eval(t), ry[0], ry[1]);
    let dist = |t: f64| x.eval(t).distance(y.eval(ty(t)));
    let ds: Vec<f64> = ts.iter().map(|&t| dist(t)).collect();
    let inside = |d: f64| d <= tol::LINEAR;
    let edge = |out: f64, inn: f64| {
        let g = |t: f64| dist(t) - tol::LINEAR;
        bisect(g, out, inn, g(out))
    };
    let n = ts.len();
    let mut found: Vec<(f64, [f64; 2])> = Vec::new();
    let mut i = 0;
    while i < n {
        if inside(ds[i]) {
            // A run of samples within the tolerance.
            let mut j = i;
            while j + 1 < n && inside(ds[j + 1]) {
                j += 1;
            }
            let bl = if i > 0 { edge(ts[i - 1], ts[i]) } else { ts[i] };
            let bh = if j + 1 < n {
                edge(ts[j + 1], ts[j])
            } else {
                ts[j]
            };
            // Curves that touch tangentially (the distance growing
            // quadratically from the touch) stay within the tolerance over a
            // run of about `sqrt(2·ρ·LINEAR)` too. The ends of such a run
            // are taken where they are half the tolerance apart, so the piece
            // the two curves then share (one edge for both) lies well within
            // the tolerance of both curves' surfaces; a run along which they
            // stay well within it is a shared piece and keeps its ends.
            let shared = (1..8).all(|k| dist(bl + (bh - bl) * k as f64 / 8.0) <= 0.1 * tol::LINEAR);
            let (bl, bh) = if shared {
                (bl, bh)
            } else {
                let (m, _) = golden_min(dist, bl, bh, 80);
                let half = |out: f64| {
                    if dist(out) <= 0.5 * tol::LINEAR {
                        out
                    } else {
                        let g = |t: f64| dist(t) - 0.5 * tol::LINEAR;
                        bisect(g, out, m, g(out))
                    }
                };
                (half(bl), half(bh))
            };
            if x.eval(bl).distance(x.eval(bh)) > 10.0 * tol::LINEAR {
                found.push((bl, [bl, bl]));
                found.push((bh, [bh, bh]));
            } else {
                let (t, _) = golden_min(dist, bl, bh, 80);
                found.push((t, [bl, bh]));
            }
            i = j + 1;
            continue;
        }
        let left = i == 0 || ds[i] <= ds[i - 1];
        let right = i + 1 == n || ds[i] <= ds[i + 1];
        // Curves crossing in space between two samples come no closer at
        // the samples than about the sample spacing.
        let spacing = x
            .eval(ts[i.saturating_sub(1)])
            .distance(x.eval(ts[(i + 1).min(n - 1)]));
        if left && right && ds[i] <= 1e3 * tol::LINEAR + spacing {
            let (a0, b0) = (ts[i.saturating_sub(1)], ts[(i + 1).min(n - 1)]);
            let (t, d) = golden_min(dist, a0, b0, 120);
            if inside(d) {
                let bl = if dist(a0) > tol::LINEAR {
                    edge(a0, t)
                } else {
                    a0
                };
                let bh = if dist(b0) > tol::LINEAR {
                    edge(b0, t)
                } else {
                    b0
                };
                found.push((t, [bl, bh]));
            }
        }
        i += 1;
    }
    found
        .into_iter()
        .map(|(t, band)| {
            let s = ty(t);
            let sin = x
                .d1(t)
                .normalize_or_zero()
                .cross(y.d1(s).normalize_or_zero())
                .length();
            let contact = if sin <= TANGENT_SIN {
                Contact::Tangent
            } else {
                Contact::Transversal
            };
            let band_y = {
                let (p, q) = (ty(band[0]), ty(band[1]));
                [p.min(q).min(s), p.max(q).max(s)]
            };
            if swap {
                Raw {
                    ta: s,
                    tb: t,
                    band_a: band_y,
                    band_b: band,
                    contact,
                }
            } else {
                Raw {
                    ta: t,
                    tb: s,
                    band_a: band,
                    band_b: band_y,
                    contact,
                }
            }
        })
        .collect()
}

/// Parameters of a spline on `[lo, hi]` finer than its radii of curvature
/// and than those of the other curve `y`.
fn spline_samples(s: &crate::spline::PlanarSpline, lo: f64, hi: f64, y: &Curve) -> Vec<f64> {
    let other = match y {
        Curve::Spline(t) => t.min_radius(),
        Curve::Circle(c) => c.radius,
        Curve::Ellipse(e) => e.a.min(e.b).powi(2) / e.a.max(e.b),
        _ => f64::INFINITY,
    };
    let h = (0.05 * s.min_radius().min(other)).max(10.0 * tol::LINEAR);
    let base = s.sample_params(lo, hi, 64);
    let mut ts = vec![lo];
    for w in base.windows(2) {
        let len = s.eval(w[0]).distance(s.eval(w[1]));
        let pieces = ((len / h).ceil() as usize).clamp(2, 4096);
        for i in 1..=pieces {
            ts.push(if i == pieces {
                w[1]
            } else {
                w[0] + (w[1] - w[0]) * i as f64 / pieces as f64
            });
        }
    }
    ts
}

/// Parameters of a B-spline curve on `[lo, hi]` finer than its radii of
/// curvature and than those of the other curve `y`.
fn bspline_samples(s: &crate::bspline::BsplineCurve, lo: f64, hi: f64, y: &Curve) -> Vec<f64> {
    let other = match y {
        Curve::Spline(t) => t.min_radius(),
        Curve::Bspline(t) => crate::sweep::min_radius(t),
        Curve::Circle(c) => c.radius,
        Curve::Ellipse(e) => e.a.min(e.b).powi(2) / e.a.max(e.b),
        _ => f64::INFINITY,
    };
    let h = (0.05 * crate::sweep::min_radius_in(s, lo, hi).min(other)).max(10.0 * tol::LINEAR);
    let base = crate::sweep::sample_params(s, lo, hi, 64);
    let mut ts = vec![lo];
    for w in base.windows(2) {
        let m = 0.5 * (w[0] + w[1]);
        let len = s.eval(w[0]).distance(s.eval(m)) + s.eval(m).distance(s.eval(w[1]));
        let pieces = ((len / h).ceil() as usize).clamp(2, 4096);
        for i in 1..=pieces {
            ts.push(if i == pieces {
                w[1]
            } else {
                w[0] + (w[1] - w[0]) * i as f64 / pieces as f64
            });
        }
    }
    ts
}

/// The plane of a conic and the right cylinder over it.
fn conic_targets(b: &Curve) -> (Implicit, Implicit) {
    match b {
        Curve::Circle(c) => (
            Implicit::Surface(Surface::Plane(Plane {
                origin: c.center,
                x: c.x,
                y: c.y,
            })),
            Implicit::Surface(Surface::Cylinder(Cylinder {
                frame: Frame {
                    origin: c.center,
                    x: c.x,
                    y: c.y,
                    z: c.x.cross(c.y),
                },
                radius: c.radius,
            })),
        ),
        Curve::Ellipse(e) => (
            Implicit::Surface(Surface::Plane(Plane {
                origin: e.center,
                x: e.x,
                y: e.y,
            })),
            Implicit::EllipticCylinder(*e),
        ),
        Curve::Line(_) | Curve::Intersection(_) | Curve::Spline(_) | Curve::Bspline(_) => {
            unreachable!("conic_targets is only called with a conic")
        }
    }
}

/// Contacts of any curve `a` (on `ra`) with the conic `b` (whole).
fn against_conic(a: &Curve, ra: [f64; 2], b: &Curve, bounded: bool) -> Vec<Raw> {
    let (plane, cyl) = conic_targets(b);
    let [lo, hi] = match a.period() {
        Some(_) => [0.0, TAU],
        None if bounded => {
            let [mlo, mhi] = line_model_range(a);
            let ext = 0.25 * (ra[1] - ra[0]) + 1.0;
            [
                (ra[0] - ext).max(mlo.min(ra[0])),
                (ra[1] + ext).min(mhi.max(ra[1])),
            ]
        }
        None => ra,
    };
    let dist_b = |t: f64| b.distance(a.eval(t));
    let mut out: Vec<Raw> = Vec::new();
    let coplanar =
        coincident_on(a, &plane, lo, hi) || (bounded && coincident_on(a, &plane, ra[0], ra[1]));
    let found: Vec<(f64, [f64; 2], Contact)> = if coplanar {
        // In the plane of B: contacts with the cylinder over B are contacts
        // with B, and their crossing / touching classification is the planar
        // one.
        contacts(a, &cyl, lo, hi)
            .into_iter()
            .map(|h| (h.t, h.band, h.contact))
            .collect()
    } else {
        let mut v = Vec::new();
        for h in contacts(a, &plane, lo, hi) {
            v.extend(in_plane_band(a, &cyl, &h, &dist_b));
        }
        v
    };
    for (t, band, contact) in found {
        let pa = a.eval(t);
        let tb = b.project(pa);
        if pa.distance(b.eval(tb)) > tol::LINEAR {
            continue;
        }
        let contact = if coplanar {
            if contact == Contact::Singular {
                Contact::Transversal
            } else {
                contact
            }
        } else {
            let s = a
                .d1(t)
                .normalize_or_zero()
                .cross(b.d1(tb).normalize_or_zero())
                .length();
            if s <= TANGENT_SIN {
                Contact::Tangent
            } else {
                Contact::Transversal
            }
        };
        let band_b = {
            let x = b.project(a.eval(band[0]));
            let y = b.project(a.eval(band[1]));
            let near = |x: f64| match b.period() {
                Some(p) => x + p * ((tb - x) / p).round(),
                None => x,
            };
            let (x, y) = (near(x), near(y));
            [x.min(y).min(tb), x.max(y).max(tb)]
        };
        out.push(Raw {
            ta: t,
            tb,
            band_a: band,
            band_b,
            contact,
        });
    }
    out
}

/// Contacts with B inside one band of A ∩ plane(B).
fn in_plane_band(
    a: &Curve,
    cyl: &Implicit,
    h: &RawHit,
    dist_b: &impl Fn(f64) -> f64,
) -> Vec<(f64, [f64; 2], Contact)> {
    let [bl, bh] = h.band;
    let mut cand = vec![h.t];
    if bh - bl > 0.0 {
        if let Some(c) = bounded_contacts(a, bl, bh, cyl) {
            cand.extend(c.iter().map(|c| c.t));
        }
    }
    let mut out: Vec<(f64, [f64; 2], Contact)> = Vec::new();
    for c in cand {
        // The closest approach around the candidate within the band.
        let w = 0.5 * (bh - bl);
        let (t, d) = if w > 0.0 {
            let (t, d) = golden_min(dist_b, (c - w).max(bl), (c + w).min(bh), 120);
            if dist_b(c) <= d {
                (c, dist_b(c))
            } else {
                (t, d)
            }
        } else {
            (c, dist_b(c))
        };
        if d > tol::LINEAR {
            continue;
        }
        if out
            .iter()
            .any(|o| a.eval(o.0).distance(a.eval(t)) <= tol::LINEAR)
        {
            continue;
        }
        // Extent of the contact inside the band.
        let g = |s: f64| dist_b(s) - tol::LINEAR;
        let lo = if g(bl) > 0.0 {
            bisect(g, bl, t, g(bl))
        } else {
            bl
        };
        let hi = if g(bh) > 0.0 {
            bisect(g, bh, t, g(bh))
        } else {
            bh
        };
        out.push((t, [lo.min(t), hi.max(t)], h.contact));
    }
    out
}

/// The overlaps of two curves on the same carrier, or `None` when the
/// carriers differ.
fn same_carrier(a: &Curve, ra: [f64; 2], b: &Curve, rb: [f64; 2]) -> Option<CurveCurveResult> {
    let (sign, offset) = match (a, b) {
        (Curve::Line(la), Curve::Line(lb)) => {
            if la.dir.cross(lb.dir).length() > tol::ANGULAR {
                return None;
            }
            let d = lb.origin - la.origin;
            if d.reject_from_normalized(la.dir).length() > tol::LINEAR {
                return None;
            }
            let sign = if la.dir.dot(lb.dir) > 0.0 { 1.0 } else { -1.0 };
            (sign, (la.origin - lb.origin).dot(lb.dir))
        }
        (Curve::Intersection(x), Curve::Intersection(y)) => {
            // Pieces of one intersection curve share its parameter.
            if !(std::sync::Arc::ptr_eq(x, y) || x == y) {
                return None;
            }
            (1.0, 0.0)
        }
        (Curve::Intersection(_), _) | (_, Curve::Intersection(_)) => return None,
        (Curve::Spline(x), Curve::Spline(y)) => {
            // Pieces of one spline share its parameter; a reversed copy runs
            // it backwards over the same domain.
            if x == y {
                (1.0, 0.0)
            } else if x.frame == y.frame && *x.curve == y.curve.reversed() {
                let [lo, hi] = y.domain();
                (-1.0, lo + hi)
            } else {
                return None;
            }
        }
        (Curve::Spline(_), _) | (_, Curve::Spline(_)) => return None,
        (Curve::Bspline(x), Curve::Bspline(y)) => {
            // Pieces of one B-spline share its parameter; a reversed copy
            // runs it backwards over the same domain.
            if std::sync::Arc::ptr_eq(x, y) || x == y {
                (1.0, 0.0)
            } else if **x == y.reversed() {
                let [lo, hi] = y.domain();
                (-1.0, lo + hi)
            } else {
                return None;
            }
        }
        (Curve::Bspline(_), _) | (_, Curve::Bspline(_)) => return None,
        (Curve::Line(_), _) | (_, Curve::Line(_)) => return None,
        _ => {
            let on = |x: &Curve, y: &Curve| {
                (0..24).all(|k| y.distance(x.eval(k as f64 / 24.0 * TAU)) <= tol::LINEAR)
            };
            if !on(a, b) || !on(b, a) {
                return None;
            }
            let t0 = b.project(a.eval(0.0));
            let sign = if a.d1(0.0).dot(b.d1(t0)) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            (sign, t0)
        }
    };
    let mut res = CurveCurveResult::default();
    // ta for a given tb.
    let inv = |tb: f64| sign * (tb - offset);
    let (m0, m1) = {
        let (x, y) = (inv(rb[0]), inv(rb[1]));
        (x.min(y), x.max(y))
    };
    let shifts: Vec<f64> = match a.period() {
        Some(p) => {
            let k = ((ra[0] - m0) / p).floor();
            (-1..=2).map(|i| (k + i as f64) * p).collect()
        }
        None => vec![0.0],
    };
    for s in shifts {
        let lo = ra[0].max(m0 + s);
        let hi = ra[1].min(m1 + s);
        if hi < lo {
            continue;
        }
        let tb_of = |ta: f64| sign * ta + offset - sign * s;
        let min_speed = match a {
            Curve::Line(_) => 1.0,
            Curve::Circle(c) => c.radius,
            Curve::Ellipse(e) => e.a.min(e.b),
            Curve::Intersection(_) => 1.0,
            Curve::Spline(x) => x.curve.d1(0.5 * (lo + hi)).length(),
            Curve::Bspline(x) => x.d1(0.5 * (lo + hi)).length(),
        };
        if (hi - lo) * min_speed > tol::LINEAR {
            let (b0, b1) = (tb_of(lo), tb_of(hi));
            res.overlaps.push(Overlap {
                a: [lo, hi],
                b: [b0.min(b1), b0.max(b1)],
                sign,
                offset: offset - sign * s,
            });
        } else {
            // The ranges only touch: a point.
            let t = 0.5 * (lo + hi);
            res.hits.push(CurveCurveHit {
                ta: t,
                tb: tb_of(t),
                point: a.eval(t),
                contact: Contact::Tangent,
                band_a: [lo, hi],
            });
        }
    }
    // A periodic window can cut one overlap in two pieces that touch: merge
    // them (the map is the same modulo the period).
    res.overlaps.sort_by(|x, y| x.a[0].total_cmp(&y.a[0]));
    let mut merged: Vec<Overlap> = Vec::new();
    for o in res.overlaps {
        match merged.last_mut() {
            Some(m) if (o.a[0] - m.a[1]).abs() <= tol::PARAM => {
                m.a[1] = o.a[1];
                let (b0, b1) = (m.sign * m.a[0] + m.offset, m.sign * m.a[1] + m.offset);
                m.b = [b0.min(b1), b0.max(b1)];
            }
            _ => merged.push(o),
        }
    }
    res.overlaps = merged;
    // Touching points inside an overlap are part of it.
    let ov = res.overlaps.clone();
    res.hits.retain(|h| {
        !ov.iter()
            .any(|o| h.ta >= o.a[0] - tol::PARAM && h.ta <= o.a[1] + tol::PARAM)
    });
    Some(res)
}

/// The closest approach of `a` on `ra` and `b` on `rb`: `(ta, tb, distance)`
/// to within `LINEAR / 10`, by branch and bound on `a`'s parameter (the
/// distance to `b` is 1-Lipschitz in space, so `|P_a'|·h/2` bounds its change
/// over an interval of length `h`). Exact for lines and circle arcs; for
/// ellipse arcs `b` the closest point within the arc is approximated by the
/// nearer end when the closest point of the whole ellipse is outside it.
pub fn min_distance(
    a: &Curve,
    ra: [f64; 2],
    b: &Curve,
    rb: [f64; 2],
) -> Result<(f64, f64, f64), IsectError> {
    validate_curve(a)?;
    validate_curve(b)?;
    check_range(a, ra[0], ra[1])?;
    check_range(b, rb[0], rb[1])?;
    let tb_of = |t: f64| b.project_in(a.eval(t), rb[0], rb[1]);
    let f = |t: f64| a.eval(t).distance(b.eval(tb_of(t)));
    let lip = speed_bound_in(a, ra[0], ra[1]);
    let eps = 0.1 * tol::LINEAR;
    let n0 = 64;
    let h0 = (ra[1] - ra[0]) / n0 as f64;
    let mut best = (ra[0], f(ra[0]));
    let mut stack: Vec<(f64, f64)> = Vec::new();
    for k in 0..n0 {
        stack.push((ra[0] + h0 * k as f64, ra[0] + h0 * (k + 1) as f64));
    }
    let mut evals = 0usize;
    while let Some((lo, hi)) = stack.pop() {
        let m = 0.5 * (lo + hi);
        let fm = f(m);
        evals += 1;
        if fm < best.1 {
            best = (m, fm);
        }
        let bound = fm - lip * 0.5 * (hi - lo);
        if bound >= best.1 - eps || lip * 0.5 * (hi - lo) < eps || evals > 200_000 {
            continue;
        }
        stack.push((lo, m));
        stack.push((m, hi));
    }
    if f(ra[1]) < best.1 {
        best = (ra[1], f(ra[1]));
    }
    // Polish.
    let w = h0.min(1e-3 * (ra[1] - ra[0]).max(1e-9));
    let (t, d) = golden_min(f, (best.0 - w).max(ra[0]), (best.0 + w).min(ra[1]), 100);
    let (t, d) = if d < best.1 { (t, d) } else { best };
    Ok((t, tb_of(t), d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::tests::Lcg;
    use crate::curve::{Circle, Ellipse};
    use crate::intersect::tests::move_curve;
    use crate::surface::tests::random_frame;
    use glam::DVec3;
    use std::f64::consts::PI;

    fn line(o: DVec3, d: DVec3) -> Curve {
        Curve::Line(Line {
            origin: o,
            dir: d.normalize(),
        })
    }

    fn circle(c: DVec3, x: DVec3, y: DVec3, r: f64) -> Curve {
        Curve::Circle(Circle {
            center: c,
            x,
            y,
            radius: r,
        })
    }

    fn ellipse(c: DVec3, x: DVec3, y: DVec3, a: f64, b: f64) -> Curve {
        Curve::Ellipse(Ellipse {
            center: c,
            x,
            y,
            a,
            b,
        })
    }

    fn check(a: &Curve, b: &Curve, r: &CurveCurveResult) {
        for h in &r.hits {
            assert!(h.ta.is_finite() && h.tb.is_finite());
            assert!(
                a.eval(h.ta).distance(h.point) <= tol::LINEAR,
                "{a:?} {b:?} {h:?}"
            );
            assert!(
                b.eval(h.tb).distance(h.point) <= tol::LINEAR,
                "{a:?} {b:?} {h:?}"
            );
        }
        for o in &r.overlaps {
            for k in 0..=10 {
                let ta = o.a[0] + (o.a[1] - o.a[0]) * k as f64 / 10.0;
                let ta = ta.clamp(-1e3, 1e3);
                let tb = o.sign * ta + o.offset;
                assert!(a.eval(ta).distance(b.eval(tb)) <= 1e-6, "{o:?}");
            }
        }
    }

    fn hits(a: &Curve, b: &Curve) -> Vec<Contact> {
        let r = curve_curve(a, b).unwrap();
        check(a, b, &r);
        // Symmetry.
        let s = curve_curve(b, a).unwrap();
        assert_eq!(s.hits.len(), r.hits.len(), "{a:?} {b:?}");
        for h in &r.hits {
            assert!(s
                .hits
                .iter()
                .any(|g| g.point.distance(h.point) < 1e-6 && g.contact == h.contact));
        }
        r.hits.iter().map(|h| h.contact).collect()
    }

    use Contact::{Tangent as G, Transversal as T};

    #[test]
    fn line_line() {
        let a = line(DVec3::ZERO, DVec3::X);
        assert_eq!(hits(&a, &line(DVec3::new(2.0, -1.0, 0.0), DVec3::Y)), [T]);
        // Skew within the tolerance and beyond it.
        assert_eq!(
            hits(&a, &line(DVec3::new(2.0, -1.0, 0.9e-6), DVec3::Y)),
            [T]
        );
        assert!(hits(&a, &line(DVec3::new(2.0, -1.0, 2e-6), DVec3::Y)).is_empty());
        // Parallel apart.
        assert!(hits(&a, &line(DVec3::new(0.0, 1.0, 0.0), DVec3::X)).is_empty());
        // Collinear: overlap with the parameter map.
        let r = curve_curve(&a, &line(DVec3::new(5.0, 0.0, 0.0), -DVec3::X)).unwrap();
        assert!(r.hits.is_empty() && r.overlaps.len() == 1);
        assert_eq!(r.overlaps[0].sign, -1.0);
        check(&a, &line(DVec3::new(5.0, 0.0, 0.0), -DVec3::X), &r);
        // Bounded collinear segments: overlapping, touching end to end, apart.
        let b = line(DVec3::new(5.0, 0.0, 0.0), DVec3::X);
        let r = curve_curve_in(&a, [0.0, 7.0], &b, [0.0, 4.0]).unwrap();
        assert_eq!(r.overlaps.len(), 1);
        assert_eq!(r.overlaps[0].a, [5.0, 7.0]);
        assert_eq!(r.overlaps[0].b, [0.0, 2.0]);
        let r = curve_curve_in(&a, [0.0, 5.0], &b, [0.0, 4.0]).unwrap();
        assert!(r.overlaps.is_empty() && r.hits.len() == 1);
        assert!((r.hits[0].ta - 5.0).abs() < 1e-12);
        let r = curve_curve_in(&a, [0.0, 4.0], &b, [0.0, 4.0]).unwrap();
        assert!(r.overlaps.is_empty() && r.hits.is_empty());
        // Crossing outside one segment.
        let c = line(DVec3::new(2.0, -1.0, 0.0), DVec3::Y);
        assert!(curve_curve_in(&a, [0.0, 1.0], &c, [0.0, 4.0])
            .unwrap()
            .hits
            .is_empty());
        let r = curve_curve_in(&a, [0.0, 2.0 - 1e-7], &c, [0.0, 4.0]).unwrap();
        assert_eq!(r.hits.len(), 1);
        assert_eq!(r.hits[0].ta, 2.0 - 1e-7);
    }

    #[test]
    fn line_conics() {
        let c = circle(DVec3::ZERO, DVec3::X, DVec3::Y, 2.0);
        assert_eq!(
            hits(&line(DVec3::new(-5.0, 1.0, 0.0), DVec3::X), &c),
            [T, T]
        );
        assert_eq!(hits(&line(DVec3::new(-5.0, 2.0, 0.0), DVec3::X), &c), [G]);
        assert!(hits(&line(DVec3::new(-5.0, 2.1, 0.0), DVec3::X), &c).is_empty());
        // Piercing the plane on the circle and inside it.
        assert_eq!(
            hits(
                &line(DVec3::new(2.0, 0.0, -3.0), DVec3::new(0.3, 0.2, 1.0)).clone(),
                &c
            )
            .len(),
            0
        );
        assert_eq!(
            hits(
                &line(DVec3::new(2.0, 0.0, 0.0), DVec3::new(0.3, 0.2, 1.0)),
                &c
            ),
            [T]
        );
        assert!(hits(&line(DVec3::new(1.0, 0.0, -1.0), DVec3::Z), &c).is_empty());
        // In the plane, tangent at a seam point.
        assert_eq!(hits(&line(DVec3::new(2.0, -3.0, 0.0), DVec3::Y), &c), [G]);
        let e = ellipse(DVec3::ZERO, DVec3::X, DVec3::Y, 4.0, 1.0);
        assert_eq!(
            hits(&line(DVec3::new(-5.0, 0.5, 0.0), DVec3::X), &e),
            [T, T]
        );
        assert_eq!(hits(&line(DVec3::new(4.0, -3.0, 0.0), DVec3::Y), &e), [G]);
        assert_eq!(hits(&line(DVec3::new(0.0, 1.0, -3.0), DVec3::Z), &e), [T]);
    }

    #[test]
    fn conic_conic() {
        let c = circle(DVec3::ZERO, DVec3::X, DVec3::Y, 2.0);
        // Coplanar circles: crossing, external and internal tangency, apart.
        assert_eq!(
            hits(&c, &circle(DVec3::X * 3.0, DVec3::X, DVec3::Y, 2.0)),
            [T, T]
        );
        assert_eq!(
            hits(&c, &circle(DVec3::X * 3.0, DVec3::X, DVec3::Y, 1.0)),
            [G]
        );
        assert_eq!(
            hits(&c, &circle(DVec3::X * 1.0, DVec3::X, DVec3::Y, 1.0)),
            [G]
        );
        assert!(hits(&c, &circle(DVec3::X * 0.5, DVec3::X, DVec3::Y, 1.0)).is_empty());
        // Circles in perpendicular planes: two great circles of a sphere.
        assert_eq!(
            hits(&c, &circle(DVec3::ZERO, DVec3::X, DVec3::Z, 2.0)),
            [T, T]
        );
        // Touching in space at one point with parallel tangents.
        assert_eq!(
            hits(
                &c,
                &circle(DVec3::new(2.0, 0.0, 1.0), DVec3::Y, DVec3::Z, 1.0)
            ),
            [G]
        );
        // Touching in space at one point at an angle.
        assert_eq!(
            hits(
                &c,
                &circle(DVec3::new(3.0, 0.0, 0.0), DVec3::X, DVec3::Z, 1.0)
            ),
            [T]
        );
        // Same circle, reversed, rotated parametrisation: overlap.
        let same = circle(DVec3::ZERO, DVec3::Y, DVec3::X, 2.0);
        let r = curve_curve(&c, &same).unwrap();
        assert_eq!(r.overlaps.len(), 1, "{r:?}");
        assert_eq!(r.overlaps[0].sign, -1.0);
        check(&c, &same, &r);
        // Arcs of the same circle.
        let r = curve_curve_in(&c, [0.0, PI], &c, [PI / 2.0, 3.0 * PI / 2.0]).unwrap();
        assert_eq!(r.overlaps.len(), 1);
        assert!((r.overlaps[0].a[0] - PI / 2.0).abs() < 1e-12);
        assert!((r.overlaps[0].a[1] - PI).abs() < 1e-12);
        let r = curve_curve_in(&c, [-0.5, 0.5], &c, [6.0, TAU]).unwrap();
        assert_eq!(r.overlaps.len(), 1, "{r:?}");
        // Ellipses crossing in four points; tangent at two; circle in ellipse.
        let e1 = ellipse(DVec3::ZERO, DVec3::X, DVec3::Y, 3.0, 1.0);
        let e2 = ellipse(DVec3::ZERO, DVec3::X, DVec3::Y, 1.0, 3.0);
        assert_eq!(hits(&e1, &e2), [T, T, T, T]);
        let e3 = ellipse(DVec3::ZERO, DVec3::X, DVec3::Y, 3.0, 2.0);
        assert_eq!(hits(&e1, &e3), [G, G]);
        assert_eq!(hits(&c, &e3), [G, G]);
        assert_eq!(
            hits(&circle(DVec3::ZERO, DVec3::X, DVec3::Y, 2.5), &e3).len(),
            4
        );
        // Same ellipse with the axes exchanged.
        let e4 = ellipse(DVec3::ZERO, DVec3::Y, -DVec3::X, 1.0, 3.0);
        let r = curve_curve(&e1, &e4).unwrap();
        assert_eq!(r.overlaps.len(), 1, "{r:?}");
        check(&e1, &e4, &r);
        // Ellipse through a circle in space.
        let e5 = ellipse(DVec3::ZERO, DVec3::X, DVec3::Z, 2.0, 5.0);
        assert_eq!(hits(&c, &e5), [T, T]);
    }

    #[test]
    fn random_curves_through_a_common_point() {
        let mut rng = Lcg(41);
        for k in 0..300 {
            let p = rng.vec(20.0);
            let make = |rng: &mut Lcg, kind: usize| -> (Curve, f64) {
                let (x, y) = rng.axes();
                let t = rng.range(0.0, TAU);
                match kind % 3 {
                    0 => (line(p - x * 3.0, x), 3.0),
                    1 => {
                        let r = rng.range(0.5, 10.0);
                        let c = p - (x * t.cos() + y * t.sin()) * r;
                        (circle(c, x, y, r), t)
                    }
                    _ => {
                        let (a, b) = (rng.range(0.5, 10.0), rng.range(0.5, 10.0));
                        let c = p - x * (a * t.cos()) - y * (b * t.sin());
                        (ellipse(c, x, y, a, b), t)
                    }
                }
            };
            let (a, _) = make(&mut rng, k);
            let (b, _) = make(&mut rng, k / 3);
            let r = curve_curve(&a, &b).unwrap();
            check(&a, &b, &r);
            if r.overlaps.is_empty() {
                assert!(
                    r.hits.iter().any(|h| h.point.distance(p) < 1e-5),
                    "{a:?} {b:?} {r:?}"
                );
            }
            // A rigid motion moves the answer.
            let f = random_frame(&mut rng);
            let (a2, b2) = (move_curve(&a, &f), move_curve(&b, &f));
            let r2 = curve_curve(&a2, &b2).unwrap();
            assert_eq!(r2.hits.len(), r.hits.len(), "{a:?} {b:?}");
        }
    }

    #[test]
    fn min_distance_matches_sampling() {
        let mut rng = Lcg(42);
        for _ in 0..60 {
            let (x, y) = rng.axes();
            let a = circle(rng.vec(5.0), x, y, rng.range(1.0, 5.0));
            let (x, y) = rng.axes();
            let b = if rng.next() < 0.5 {
                line(rng.vec(5.0), x)
            } else {
                circle(rng.vec(5.0), x, y, rng.range(1.0, 5.0))
            };
            let rb = if b.period().is_some() {
                [0.0, TAU]
            } else {
                [-20.0, 20.0]
            };
            let (ta, tb, d) = min_distance(&a, [0.0, TAU], &b, rb).unwrap();
            assert!((a.eval(ta).distance(b.eval(tb)) - d).abs() < 1e-9);
            for i in 0..2000 {
                let t = TAU * i as f64 / 2000.0;
                let q = a.eval(t);
                let s = b.project_in(q, rb[0], rb[1]);
                assert!(q.distance(b.eval(s)) >= d - 1e-6, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn invalid_inputs() {
        let a = line(DVec3::ZERO, DVec3::X);
        let bad = Curve::Circle(Circle {
            center: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::X,
            radius: 1.0,
        });
        assert!(curve_curve(&a, &bad).is_err());
        assert!(curve_curve_in(&a, [1.0, 0.0], &a, [0.0, 1.0]).is_err());
        assert!(min_distance(&a, [0.0, f64::INFINITY], &a, [0.0, 1.0]).is_err());
    }
}
