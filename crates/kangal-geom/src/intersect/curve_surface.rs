// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve / surface intersection for every analytic pair
//! (docs/design/intersections.md §2).
//!
//! 1. **Coincidence**: the curve is algebraic of low degree, so if it lies
//!    within `LINEAR` of the surface at many well spread samples it lies in
//!    the surface (the restricted equation of degree `n` vanishing at more
//!    than `2n` points vanishes identically).
//! 2. **Candidates**: the real roots and the local extrema of the restricted
//!    equation (see `implicit.rs`), isolated by derivative recursion — no
//!    root is missed. Extrema near zero are refined by golden section on the
//!    exact distance: that is where tangent (touching) contacts are.
//! 3. **Bands**: the set of parameters where the exact signed distance is
//!    within `LINEAR` is built from the sorted candidates (between two
//!    consecutive candidates the equation is monotone); every band becomes
//!    one hit. Two crossings closer than the tolerance are one contact.
//! 4. **Classification** by the sign of the distance on both sides of the
//!    band: opposite signs → `Transversal` (the curve crosses), same sign →
//!    `Tangent` (it touches). At a cone apex the normal is undefined:
//!    `Singular`.

use super::implicit::{charts, Implicit};
use super::poly::{bisect, golden_min, roots_and_extrema};
use super::sampled::{marched_contacts, sampled_contacts};
use super::{Contact, CurveSurfaceHit, CurveSurfaceResult, IsectError};
use crate::curve::Curve;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;
use std::f64::consts::TAU;

/// A contact of a curve with an implicit target, on the curve only.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RawHit {
    pub t: f64,
    pub band: [f64; 2],
    pub contact: Contact,
    pub angle: f64,
}

/// The parameter interval of a line considered when it is unbounded.
pub(crate) fn line_model_range(curve: &Curve) -> [f64; 2] {
    match curve {
        Curve::Line(l) => {
            let t = l.project(DVec3::ZERO);
            let r = 3f64.sqrt() * tol::MODEL_SIZE;
            let d = l.eval(t).length();
            if d >= r {
                return [t, t];
            }
            let h = (r * r - d * d).sqrt();
            [t - h, t + h]
        }
        Curve::Intersection(m) => m.range(),
        Curve::Spline(s) => s.domain(),
        Curve::Bspline(b) => b.domain(),
        _ => [0.0, TAU],
    }
}

/// [`speed_bound_in`] of an intersection curve: its parameter is the chord
/// length of the skeleton, a little shorter than the arc length.
pub(super) const SKELETON_SPEED: f64 = 1.5;

/// Maximum speed `|P'(t)|` of the curve over `[lo, hi]` (B-spline curves
/// are sampled there only; the others' bound holds everywhere).
pub(crate) fn speed_bound_in(curve: &Curve, lo: f64, hi: f64) -> f64 {
    match curve {
        Curve::Line(_) => 1.0,
        Curve::Circle(c) => c.radius,
        Curve::Ellipse(e) => e.a.max(e.b),
        Curve::Intersection(_) => SKELETON_SPEED,
        Curve::Bspline(b) => {
            1.5 * crate::sweep::sample_params(b, lo, hi, 64)
                .windows(2)
                .flat_map(|w| [w[0], 0.5 * (w[0] + w[1]), w[1]])
                .map(|t| b.d1(t).length())
                .fold(0.0, f64::max)
        }
        Curve::Spline(s) => {
            let [a, b] = s.domain();
            1.5 * s
                .sample_params(a, b, 64)
                .iter()
                .map(|&t| s.curve.d1(t).length())
                .fold(0.0, f64::max)
        }
    }
}

/// Whether the curve lies within `LINEAR` of the target on `[lo, hi]`.
pub(crate) fn coincident_on(curve: &Curve, imp: &Implicit, lo: f64, hi: f64) -> bool {
    let n = 16 * imp.degree() + 17;
    (0..=n).all(|k| {
        let t = lo + (hi - lo) * k as f64 / n as f64;
        imp.sdist(curve.eval(t)).abs() <= tol::LINEAR
    })
}

/// All contacts of `curve` with `imp` on `[lo, hi]`. For periodic curves
/// `[lo, hi]` must be one full period (the walk is cyclic). The caller has
/// already excluded coincidence.
pub(crate) fn contacts(curve: &Curve, imp: &Implicit, lo: f64, hi: f64) -> Vec<RawHit> {
    let periodic = curve.period().is_some();
    let dist = |t: f64| imp.sdist(curve.eval(t));
    let centre = match imp {
        Implicit::Surface(Surface::Plane(p)) => p.origin,
        Implicit::Surface(Surface::Cylinder(c)) => c.frame.origin,
        Implicit::Surface(Surface::Cone(c)) => c.apex(),
        Implicit::Surface(Surface::Sphere(s)) => s.frame.origin,
        Implicit::Surface(Surface::Torus(t)) => t.frame.origin,
        Implicit::Surface(Surface::Extrusion(x)) => x.frame.origin,
        Implicit::Surface(Surface::Sweep(x)) => x.eval(glam::DVec2::ZERO),
        Implicit::Surface(Surface::Bspline(x)) => x.point(0, 0),
        Implicit::EllipticCylinder(e) => e.center,
    };

    // Candidates: roots and extrema of the restricted equation, the ends.
    let mut roots = Vec::new();
    let mut extrema = Vec::new();
    for ch in charts(curve, lo, hi, centre) {
        let p = imp.on_chart(&ch);
        let (r, e) = roots_and_extrema(&p, ch.lo, ch.hi);
        roots.extend(r.into_iter().map(|w| ch.t(w)));
        extrema.extend(e.into_iter().map(|w| ch.t(w)));
        // The chart ends are candidates too (shared by the two charts of a
        // circle): an extremum exactly there is not "strictly inside".
        extrema.push(ch.t(ch.lo));
        extrema.push(ch.t(ch.hi));
    }
    let norm = |t: f64| {
        if periodic {
            lo + (t - lo).rem_euclid(TAU)
        } else {
            t.clamp(lo, hi)
        }
    };
    let mut cand: Vec<f64> = roots.iter().chain(&extrema).map(|&t| norm(t)).collect();
    if !periodic {
        cand.push(lo);
        cand.push(hi);
    } else {
        cand.push(lo);
    }
    sort_dedup(&mut cand);

    // Refine the extrema that come close to the surface: the true minimum of
    // |distance| between the neighbouring candidates (a tangent contact).
    let mut refined = Vec::new();
    for &e in &extrema {
        let e = norm(e);
        if dist(e).abs() > 1e3 * tol::LINEAR {
            continue;
        }
        let i = cand.partition_point(|&c| c < e);
        let prev = if i > 0 {
            cand[i - 1]
        } else if periodic {
            cand[cand.len() - 1] - TAU
        } else {
            lo
        };
        let next = if i + 1 < cand.len() {
            cand[i + 1]
        } else if periodic {
            cand[0] + TAU
        } else {
            hi
        };
        let (a, b) = (prev.min(e), next.max(e));
        let (t, _) = golden_min(|t| dist(t).abs(), a, b, 120);
        refined.push(norm(t));
    }
    cand.extend(refined);
    sort_dedup(&mut cand);

    let mut pts: Vec<(f64, f64)> = cand.iter().map(|&t| (t, dist(t))).collect();
    let inside = |d: f64| d.abs() <= tol::LINEAR;
    if periodic {
        // Rotate so the walk starts and ends at an outside candidate.
        let Some(k) = pts.iter().position(|p| !inside(p.1)) else {
            // Within the tolerance everywhere we looked: report one band.
            return vec![RawHit {
                t: lo,
                band: [lo, hi],
                contact: Contact::Tangent,
                angle: 0.0,
            }];
        };
        pts.rotate_left(k);
        let first = pts[0].0;
        for p in pts.iter_mut() {
            if p.0 < first {
                p.0 += TAU;
            }
        }
        pts.push((first + TAU, pts[0].1));
    }

    let edge = |out: f64, inn: f64| {
        let g = |t: f64| dist(t).abs() - tol::LINEAR;
        bisect(g, out, inn, g(out))
    };
    let mut hits = Vec::new();
    let mut i = 0;
    while i < pts.len() {
        if !inside(pts[i].1) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < pts.len() && inside(pts[j + 1].1) {
            j += 1;
        }
        let band_lo = if i > 0 {
            edge(pts[i - 1].0, pts[i].0)
        } else {
            pts[i].0
        };
        let band_hi = if j + 1 < pts.len() {
            edge(pts[j + 1].0, pts[j].0)
        } else {
            pts[j].0
        };
        let left = if i > 0 { pts[i - 1].1 } else { dist(band_lo) };
        let right = if j + 1 < pts.len() {
            pts[j + 1].1
        } else {
            dist(band_hi)
        };
        let crosses = (left < 0.0) != (right < 0.0) && left != 0.0 && right != 0.0;
        // The exact zero of the distance when it changes sign over the band,
        // else the candidate closest to the surface.
        let (dl, dh) = (dist(band_lo), dist(band_hi));
        let t = if crosses && (dl < 0.0) != (dh < 0.0) {
            bisect(dist, band_lo, band_hi, dl)
        } else if !crosses {
            let side = if left != 0.0 { left } else { right };
            deepest(&dist, band_lo, band_hi, side, best_of(&pts[i..=j]))
        } else {
            best_of(&pts[i..=j])
        };
        let p = curve.eval(t);
        let tan = curve.d1(t).normalize_or_zero();
        let angle = tan.dot(imp.grad(p)).abs().min(1.0).asin();
        let singular = match imp {
            Implicit::Surface(s @ Surface::Cone(_)) => s.pole_at(p, tol::LINEAR).is_some(),
            _ => false,
        };
        let contact = if singular {
            Contact::Singular
        } else if crosses {
            Contact::Transversal
        } else {
            Contact::Tangent
        };
        let t = if periodic {
            lo + (t - lo).rem_euclid(TAU)
        } else {
            t
        };
        // Keep the band around t (periodic bands may cross the period end).
        let (bl, bh) = if periodic {
            let off = t - nearest(t, band_lo, band_hi);
            (band_lo + off, band_hi + off)
        } else {
            (band_lo, band_hi)
        };
        hits.push(RawHit {
            t,
            band: [bl.min(t), bh.max(t)],
            contact,
            angle,
        });
        i = j + 1;
    }
    hits.sort_by(|a, b| a.t.total_cmp(&b.t));
    hits
}

/// Shift (a multiple of 2π) that brings the band `[lo, hi]` around `t`:
/// returns the representative of `t` modulo 2π closest to the band.
fn nearest(t: f64, lo: f64, hi: f64) -> f64 {
    let mid = 0.5 * (lo + hi);
    t + TAU * ((mid - t) / TAU).round()
}

/// The point of a tangent contact over its band `[lo, hi]` when the curve
/// dips through the surface inside it: the extremum of the signed distance
/// away from the side the curve stays on outside the band (`side`, the
/// distance there), where the exact tangent curve of the faces lies. A
/// curve dipping into the surface by less than the tolerance crosses it
/// twice inside the band; the smallest `|distance|` (`fallback`) would be
/// one of those crossings, off the tangent curve by up to the band's half
/// width (booleans.md §15). A curve that does not dip through (it touches,
/// or runs on the surface) keeps `fallback`.
pub(super) fn deepest(
    dist: &dyn Fn(f64) -> f64,
    lo: f64,
    hi: f64,
    side: f64,
    fallback: f64,
) -> f64 {
    let s = if side < 0.0 { -1.0 } else { 1.0 };
    let (t, d) = golden_min(|t| s * dist(t), lo, hi, 120);
    if d < -1e-3 * tol::LINEAR {
        t
    } else {
        fallback
    }
}

fn best_of(pts: &[(f64, f64)]) -> f64 {
    pts.iter()
        .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .map(|p| p.0)
        .unwrap_or(0.0)
}

fn sort_dedup(v: &mut Vec<f64>) {
    v.retain(|t| t.is_finite());
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() <= 1e-15 * (1.0 + a.abs()));
}

pub(crate) fn validate_curve(c: &Curve) -> Result<(), IsectError> {
    c.validate().map_err(IsectError::InvalidCurve)
}

/// The surface as the intersections work on it, checked: a swept fillet or
/// chamfer face is intersected as its exact NURBS form
/// ([`crate::sweep::SweepSurface::to_bspline`], same parameters), every other
/// surface as it is. So a cut, a probe or a ray near a free-form fillet works
/// as near any other B-spline face.
pub(crate) fn intersectable(s: &Surface) -> Result<std::borrow::Cow<'_, Surface>, IsectError> {
    s.validate().map_err(IsectError::InvalidSurface)?;
    match s {
        Surface::Sweep(x) => x
            .to_bspline()
            .map(|b| std::borrow::Cow::Owned(Surface::Bspline(b)))
            .ok_or(IsectError::InvalidSurface(
                "a swept fillet or chamfer surface has no NURBS form",
            )),
        _ => Ok(std::borrow::Cow::Borrowed(s)),
    }
}

fn to_hit(curve: &Curve, s: &Surface, h: RawHit) -> CurveSurfaceHit {
    let point = curve.eval(h.t);
    CurveSurfaceHit {
        t: h.t,
        point,
        uv: s.project(point),
        contact: h.contact,
        angle: h.angle,
        band: h.band,
    }
}

/// All intersections of the whole curve with the whole surface (lines within
/// the model space, see [`tol::MODEL_SIZE`]). Parameters of periodic curves
/// are in `[0, 2π)`.
pub fn curve_surface(curve: &Curve, surface: &Surface) -> Result<CurveSurfaceResult, IsectError> {
    validate_curve(curve)?;
    let surface = &*intersectable(surface)?;
    let [lo, hi] = line_model_range(curve);
    if curve.marched().is_some() || sampled(curve, surface) {
        return curve_surface_in(curve, lo, hi, surface);
    }
    let imp = Implicit::Surface(surface.clone());
    if coincident_on(curve, &imp, lo, hi) {
        return Ok(CurveSurfaceResult {
            hits: Vec::new(),
            on_surface: Some([lo, hi]),
        });
    }
    let hits = contacts(curve, &imp, lo, hi)
        .into_iter()
        .map(|h| to_hit(curve, surface, h))
        .collect();
    Ok(CurveSurfaceResult {
        hits,
        on_surface: None,
    })
}

/// Intersections of the curve on `[t0, t1]` (an edge) with the surface.
///
/// The mathematics is that of the whole curve; the range only filters: a
/// contact whose band reaches into the range is kept, its parameter clamped
/// into the range, and a contact within `LINEAR` of an end is moved exactly
/// onto that end (so splitting an edge there never makes a sliver).
pub fn curve_surface_in(
    curve: &Curve,
    t0: f64,
    t1: f64,
    surface: &Surface,
) -> Result<CurveSurfaceResult, IsectError> {
    validate_curve(curve)?;
    check_range(curve, t0, t1)?;
    if let Curve::Bspline(b) = curve {
        if super::ssi_revolved::passes_by(b, [t0, t1], surface) {
            return Ok(CurveSurfaceResult {
                hits: Vec::new(),
                on_surface: None,
            });
        }
    }
    let surface = &*intersectable(surface)?;
    if crate::interrupt::poll() {
        return Err(IsectError::Stopped);
    }
    let imp = Implicit::Surface(surface.clone());
    let hits = bounded_contacts(curve, t0, t1, &imp);
    match hits {
        None => Ok(CurveSurfaceResult {
            hits: Vec::new(),
            on_surface: Some([t0, t1]),
        }),
        Some(h) => Ok(CurveSurfaceResult {
            hits: h.into_iter().map(|h| to_hit(curve, surface, h)).collect(),
            on_surface: None,
        }),
    }
}

pub(crate) fn check_range(curve: &Curve, t0: f64, t1: f64) -> Result<(), IsectError> {
    if !t0.is_finite() || !t1.is_finite() || t0 > t1 {
        return Err(IsectError::InvalidRange);
    }
    if let Some(p) = curve.period() {
        if t1 - t0 > p + tol::PARAM {
            return Err(IsectError::InvalidRange);
        }
    }
    Ok(())
}

/// Whether contacts of `curve` with `surface` are found by sampling
/// ([`sampled_contacts`]): splines and B-spline curves, and anything against
/// an extrusion or a B-spline surface.
fn sampled(curve: &Curve, surface: &Surface) -> bool {
    matches!(curve, Curve::Spline(_) | Curve::Bspline(_))
        || matches!(surface, Surface::Extrusion(_) | Surface::Bspline(_))
}

/// Contacts on `[t0, t1]`; `None` when the curve lies on the target there.
pub(crate) fn bounded_contacts(
    curve: &Curve,
    t0: f64,
    t1: f64,
    imp: &Implicit,
) -> Option<Vec<RawHit>> {
    let raw = if let Curve::Intersection(m) = curve {
        marched_contacts(m, t0, t1, imp)?
    } else if matches!(curve, Curve::Spline(_) | Curve::Bspline(_))
        || matches!(
            imp,
            Implicit::Surface(Surface::Extrusion(_) | Surface::Bspline(_))
        )
    {
        sampled_contacts(curve, t0, t1, imp)?
    } else {
        if coincident_on(curve, imp, t0, t1) {
            return None;
        }
        match curve.period() {
            Some(_) => contacts(curve, imp, 0.0, TAU),
            None => {
                let [mlo, mhi] = line_model_range(curve);
                let ext = 0.25 * (t1 - t0) + 1.0;
                let lo = (t0 - ext).max(mlo.min(t0));
                let hi = (t1 + ext).min(mhi.max(t1));
                contacts(curve, imp, lo, hi)
            }
        }
    };
    let period = curve.period();
    let closed = period.is_some_and(|p| t1 - t0 >= p - tol::PARAM);
    let p0 = curve.eval(t0);
    let p1 = curve.eval(t1);
    let mut out: Vec<RawHit> = Vec::new();
    for h in raw {
        // Bring the hit into the range window.
        let (t, band) = match period {
            Some(p) => {
                let s = t0 + (h.t - t0).rem_euclid(p);
                let off = s - h.t;
                // The band may reach the range from the far side of the window.
                let b = [h.band[0] + off, h.band[1] + off];
                if b[0] > t1 && b[0] - p <= t1 && !closed {
                    (s - p, [b[0] - p, b[1] - p])
                } else {
                    (s, b)
                }
            }
            None => (h.t, h.band),
        };
        if band[1] < t0 || band[0] > t1 {
            // The band may still reach the range end through the window wrap.
            if let Some(p) = period {
                if band[1] - p >= t0 && band[0] - p <= t1 {
                    let tt = (t - p).clamp(t0, t1);
                    out.push(RawHit {
                        t: tt,
                        band: [(band[0] - p).max(t0), (band[1] - p).min(t1)],
                        ..h
                    });
                }
            }
            continue;
        }
        let mut t = t.clamp(t0, t1);
        let pt = curve.eval(t);
        if pt.distance(p0) <= tol::LINEAR {
            t = t0;
        } else if pt.distance(p1) <= tol::LINEAR {
            t = if closed { t0 } else { t1 };
        }
        out.push(RawHit {
            t,
            band: [band[0].max(t0), band[1].min(t1)],
            ..h
        });
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out.dedup_by(|a, b| (a.t - b.t).abs() <= tol::PARAM);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::super::signed_distance;
    use super::*;
    use crate::curve::tests::Lcg;
    use crate::curve::{Circle, Ellipse, Line};
    use crate::geom::{Frame, Plane};
    use crate::surface::tests::random_frame;
    use crate::surface::{Cone, Cylinder, Sphere, Torus};
    use glam::DVec2;
    use std::f64::consts::{FRAC_PI_2, PI};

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

    fn plane_xy(z: f64) -> Surface {
        Surface::Plane(Plane {
            origin: DVec3::Z * z,
            x: DVec3::X,
            y: DVec3::Y,
        })
    }

    fn cyl(r: f64) -> Surface {
        Surface::Cylinder(Cylinder {
            frame: Frame::WORLD,
            radius: r,
        })
    }

    fn sphere(r: f64) -> Surface {
        Surface::Sphere(Sphere {
            frame: Frame::WORLD,
            radius: r,
        })
    }

    fn torus(big: f64, small: f64) -> Surface {
        Surface::Torus(Torus {
            frame: Frame::WORLD,
            major: big,
            minor: small,
        })
    }

    fn cone(r: f64, a: f64) -> Surface {
        Surface::Cone(Cone {
            frame: Frame::WORLD,
            radius: r,
            half_angle: a,
        })
    }

    /// Every hit lies on both; returns the kinds sorted by t.
    fn verify(c: &Curve, s: &Surface, r: &CurveSurfaceResult) -> Vec<Contact> {
        for h in &r.hits {
            assert!(h.t.is_finite() && h.angle.is_finite());
            assert!(c.eval(h.t).distance(h.point) < 1e-9);
            assert!(
                signed_distance(s, h.point).abs() <= tol::LINEAR,
                "{c:?} {s:?} {h:?}"
            );
            assert!(s.eval(h.uv).distance(h.point) <= 2.0 * tol::LINEAR, "{h:?}");
            assert!(h.band[0] <= h.t && h.t <= h.band[1]);
        }
        r.hits.iter().map(|h| h.contact).collect()
    }

    fn kinds(c: &Curve, s: &Surface) -> Vec<Contact> {
        let r = curve_surface(c, s).unwrap();
        assert!(r.on_surface.is_none(), "{c:?} {s:?}");
        verify(c, s, &r)
    }

    use Contact::{Singular as S, Tangent as G, Transversal as T};

    #[test]
    fn line_plane() {
        assert_eq!(
            kinds(
                &line(DVec3::ZERO, DVec3::new(1.0, 0.0, 1.0)),
                &plane_xy(2.0)
            ),
            [T]
        );
        // Parallel off the plane: nothing; in the plane: coincident.
        assert!(kinds(&line(DVec3::Z, DVec3::X), &plane_xy(0.0)).is_empty());
        let r = curve_surface(&line(DVec3::Z, DVec3::X), &plane_xy(1.0)).unwrap();
        assert!(r.on_surface.is_some() && r.hits.is_empty());
        // Within the tolerance but not in it.
        let r = curve_surface(&line(DVec3::Z * 0.5e-6, DVec3::X), &plane_xy(0.0)).unwrap();
        assert!(r.on_surface.is_some());
    }

    #[test]
    fn line_quadrics() {
        let c = cyl(2.0);
        assert_eq!(
            kinds(&line(DVec3::new(-5.0, 0.0, 1.0), DVec3::X), &c),
            [T, T]
        );
        // Tangent line.
        let k = kinds(&line(DVec3::new(-5.0, 2.0, 1.0), DVec3::X), &c);
        assert_eq!(k, [G]);
        // Just missing and just crossing (within tolerance: one tangent contact).
        assert!(kinds(&line(DVec3::new(-5.0, 2.0 + 1e-5, 1.0), DVec3::X), &c).is_empty());
        assert_eq!(
            kinds(&line(DVec3::new(-5.0, 2.0 - 1e-13, 1.0), DVec3::X), &c),
            [G]
        );
        // Parallel to the axis: on it or not.
        let r = curve_surface(&line(DVec3::new(2.0, 0.0, 0.0), DVec3::Z), &c).unwrap();
        assert!(r.on_surface.is_some());
        assert!(kinds(&line(DVec3::new(1.0, 0.0, 0.0), DVec3::Z), &c).is_empty());
        let s = sphere(3.0);
        assert_eq!(
            kinds(&line(DVec3::new(-9.0, 1.0, 1.0), DVec3::X), &s),
            [T, T]
        );
        assert_eq!(kinds(&line(DVec3::new(-9.0, 3.0, 0.0), DVec3::X), &s), [G]);
        // Through the poles.
        let r = curve_surface(&line(DVec3::ZERO, DVec3::Z), &s).unwrap();
        assert_eq!(verify(&line(DVec3::ZERO, DVec3::Z), &s, &r), [T, T]);
    }

    #[test]
    fn line_cone_nappe_and_apex() {
        let k = cone(0.0, 0.5);
        // A horizontal line above the apex crosses the nappe twice; below the
        // apex (the other nappe of the double cone) not at all.
        assert_eq!(
            kinds(&line(DVec3::new(-9.0, 0.0, 2.0), DVec3::X), &k),
            [T, T]
        );
        assert!(kinds(&line(DVec3::new(-9.0, 0.0, -2.0), DVec3::X), &k).is_empty());
        // Along the axis: through the apex only.
        assert_eq!(kinds(&line(DVec3::new(0.0, 0.0, -5.0), DVec3::Z), &k), [S]);
        // A generator: coincident; a generator line of the other nappe: on
        // the double cone but only its apex is on the nappe.
        let g = line(DVec3::ZERO, DVec3::new(0.5f64.tan(), 0.0, 1.0));
        assert!(curve_surface(&g, &k).unwrap().on_surface.is_none());
        let r = curve_surface(&g, &k).unwrap();
        // Half of the line is on the nappe: reported as a single band.
        assert_eq!(r.hits.len(), 1);
        // Tangent to the nappe along a generator direction offset: parallel
        // to a generator, crossing once.
        let par = line(
            DVec3::new(-1.0, 0.0, 0.0),
            DVec3::new(0.5f64.tan(), 0.0, 1.0),
        );
        assert_eq!(kinds(&par, &k), [T]);
        // Truncated cone with negative angle.
        let k2 = cone(3.0, -0.4);
        assert_eq!(
            kinds(&line(DVec3::new(-9.0, 0.0, 1.0), DVec3::X), &k2),
            [T, T]
        );
        let above = 3.0 / 0.4f64.tan() + 1.0;
        assert!(kinds(&line(DVec3::new(-9.0, 0.0, above), DVec3::X), &k2).is_empty());
    }

    #[test]
    fn line_torus_up_to_four() {
        let t = torus(5.0, 1.0);
        assert_eq!(
            kinds(&line(DVec3::new(-9.0, 0.0, 0.0), DVec3::X), &t),
            [T, T, T, T]
        );
        // Tangent to the top: one touching line along the top circle direction.
        assert_eq!(
            kinds(&line(DVec3::new(-9.0, 0.0, 1.0), DVec3::X), &t),
            [G, G]
        );
        // Tangent to the inner equator, crossing the outer one.
        assert_eq!(
            kinds(&line(DVec3::new(-9.0, 4.0, 0.0), DVec3::X), &t),
            [T, G, T]
        );
        // Along the axis: nothing.
        assert!(kinds(&line(DVec3::ZERO, DVec3::Z), &t).is_empty());
        // Vertical tangent to the outside.
        assert_eq!(kinds(&line(DVec3::new(6.0, 0.0, 0.0), DVec3::Z), &t), [G]);
    }

    #[test]
    fn circles_and_ellipses() {
        // Circle / plane: two crossings, tangent, in the plane.
        let c = circle(DVec3::ZERO, DVec3::X, DVec3::Z, 2.0);
        assert_eq!(kinds(&c, &plane_xy(1.0)).len(), 2);
        assert_eq!(kinds(&c, &plane_xy(2.0)), [G]);
        let flat = circle(DVec3::Z, DVec3::X, DVec3::Y, 2.0);
        assert!(curve_surface(&flat, &plane_xy(1.0))
            .unwrap()
            .on_surface
            .is_some());
        // Circle on a sphere, a cylinder, a torus, a cone: coincident.
        assert!(curve_surface(&flat, &cyl(2.0))
            .unwrap()
            .on_surface
            .is_some());
        let lat = circle(DVec3::Z * 1.0, DVec3::X, DVec3::Y, 3f64.sqrt());
        assert!(curve_surface(&lat, &sphere(2.0))
            .unwrap()
            .on_surface
            .is_some());
        let tube = circle(DVec3::X * 5.0, DVec3::X, DVec3::Z, 1.0);
        assert!(curve_surface(&tube, &torus(5.0, 1.0))
            .unwrap()
            .on_surface
            .is_some());
        let k = cone(1.0, 0.3);
        let at = circle(
            DVec3::Z * 2.0,
            DVec3::Y,
            -DVec3::X,
            1.0 + 2.0 * 0.3f64.tan(),
        );
        assert!(curve_surface(&at, &k).unwrap().on_surface.is_some());
        // Villarceau circle of a torus: coincident.
        let (big, small): (f64, f64) = (5.0, 3.0);
        let tilt = (small / big).asin();
        let y = DVec3::new(0.0, tilt.cos(), tilt.sin());
        let v = circle(DVec3::X * small, DVec3::X, y, big);
        assert!(curve_surface(&v, &torus(big, small))
            .unwrap()
            .on_surface
            .is_some());
        // Ellipse / cylinder: an oblique section is coincident.
        let th: f64 = 0.7;
        let e = ellipse(
            DVec3::ZERO,
            DVec3::new(th.cos(), 0.0, th.sin()),
            DVec3::Y,
            2.0 / th.cos(),
            2.0,
        );
        assert!(curve_surface(&e, &cyl(2.0)).unwrap().on_surface.is_some());
        // Ellipse / torus (degree 8): a flat ellipse from ρ = 7 to ρ = 3 crosses
        // the tube twice per quadrant.
        let e = ellipse(DVec3::ZERO, DVec3::X, DVec3::Y, 7.0, 3.0);
        assert_eq!(kinds(&e, &torus(5.0, 1.0)), [T; 8]);
        // Touching the outer equator at two points, crossing the inner one
        // four times.
        let e = ellipse(DVec3::ZERO, DVec3::X, DVec3::Y, 6.0, 2.0);
        let k = kinds(&e, &torus(5.0, 1.0));
        assert_eq!(k.len(), 6);
        assert_eq!(k.iter().filter(|&&k| k == G).count(), 2, "{k:?}");
        // Inside the tube, touching the outer equator twice.
        let e = ellipse(DVec3::ZERO, DVec3::X, DVec3::Y, 6.0, 5.0);
        assert_eq!(kinds(&e, &torus(5.0, 1.0)), [G, G]);
        // Through the sphere poles.
        let m = circle(DVec3::ZERO, DVec3::Z, DVec3::X, 3.0);
        assert_eq!(kinds(&m, &sphere(2.0)).len(), 0);
        // In the tangent plane at the pole, through the pole.
        let m = circle(DVec3::new(1.0, 0.0, 2.0), DVec3::X, DVec3::Y, 1.0);
        assert_eq!(kinds(&m, &sphere(2.0)), [G]);
    }

    #[test]
    fn circle_through_cone_apex() {
        let k = cone(0.0, 0.6);
        let c = circle(DVec3::X, DVec3::X, DVec3::Y, 1.0);
        let r = kinds(&c, &k);
        assert!(r.contains(&S), "{r:?}");
    }

    #[test]
    fn hits_at_the_seam_of_a_circle() {
        // The circle meets the plane exactly at t = 0 and t = π.
        let c = circle(DVec3::ZERO, DVec3::X, DVec3::Z, 2.0);
        let s = Surface::Plane(Plane {
            origin: DVec3::ZERO,
            x: DVec3::Y,
            y: DVec3::X,
        });
        let r = curve_surface(&c, &s).unwrap();
        let ts: Vec<f64> = r.hits.iter().map(|h| h.t).collect();
        assert_eq!(ts.len(), 2, "{r:?}");
        assert!(ts[0].abs() < 1e-9 || (ts[0] - TAU).abs() < 1e-9, "{ts:?}");
        assert!((ts[1] - PI).abs() < 1e-9);
    }

    #[test]
    fn bounded_ranges_and_ends() {
        let c = cyl(2.0);
        let l = line(DVec3::new(-5.0, 0.0, 1.0), DVec3::X);
        // Hits at t = 3 and t = 7.
        let r = curve_surface_in(&l, 0.0, 5.0, &c).unwrap();
        assert_eq!(r.hits.len(), 1);
        assert!((r.hits[0].t - 3.0).abs() < 1e-12);
        // A hit within LINEAR of the end moves onto it.
        let r = curve_surface_in(&l, 0.0, 3.0 - 0.4e-6, &c).unwrap();
        assert_eq!(r.hits.len(), 1);
        assert_eq!(r.hits[0].t, 3.0 - 0.4e-6);
        let r = curve_surface_in(&l, 3.0 + 0.4e-6, 6.0, &c).unwrap();
        assert_eq!(r.hits[0].t, 3.0 + 0.4e-6);
        assert!(curve_surface_in(&l, 3.1, 6.0, &c).unwrap().hits.is_empty());
        // An arc across the seam.
        let k = circle(DVec3::ZERO, DVec3::X, DVec3::Z, 2.0);
        let s = Surface::Plane(Plane {
            origin: DVec3::ZERO,
            x: DVec3::Y,
            y: DVec3::X,
        });
        let r = curve_surface_in(&k, -0.5, 0.5, &s).unwrap();
        assert_eq!(r.hits.len(), 1);
        assert!(r.hits[0].t.abs() < 1e-9);
        let r = curve_surface_in(&k, 0.5, TAU - 0.5, &s).unwrap();
        assert_eq!(r.hits.len(), 1);
        assert!((r.hits[0].t - PI).abs() < 1e-9);
        // A full closed range reports the seam hit once.
        let r = curve_surface_in(&k, 0.0, TAU, &s).unwrap();
        assert_eq!(r.hits.len(), 2);
        // A coincident range.
        let r = curve_surface_in(&line(DVec3::new(2.0, 0.0, 0.0), DVec3::Z), 0.0, 1.0, &c).unwrap();
        assert_eq!(r.on_surface, Some([0.0, 1.0]));
        assert!(curve_surface_in(&l, 2.0, 1.0, &c).is_err());
        assert!(curve_surface_in(&l, f64::NAN, 1.0, &c).is_err());
    }

    #[test]
    fn invalid_inputs_are_errors() {
        let bad = Curve::Line(Line {
            origin: DVec3::ZERO,
            dir: DVec3::ZERO,
        });
        assert!(curve_surface(&bad, &plane_xy(0.0)).is_err());
        assert!(curve_surface(&line(DVec3::ZERO, DVec3::X), &torus(1.0, 2.0)).is_err());
        let nan = line(DVec3::NAN, DVec3::X);
        assert!(curve_surface(&nan, &plane_xy(0.0)).is_err());
    }

    fn random_surface(rng: &mut Lcg, k: usize) -> Surface {
        let frame = random_frame(rng);
        let r = rng.range(0.5, 10.0);
        match k % 5 {
            0 => Surface::Plane(Plane {
                origin: frame.origin,
                x: frame.x,
                y: frame.y,
            }),
            1 => Surface::Cylinder(Cylinder { frame, radius: r }),
            2 => Surface::Cone(Cone {
                frame,
                radius: if k % 3 == 0 { 0.0 } else { r },
                half_angle: rng.range(0.15, 1.3) * if k % 2 == 0 { 1.0 } else { -1.0 },
            }),
            3 => Surface::Sphere(Sphere { frame, radius: r }),
            _ => Surface::Torus(Torus {
                frame,
                major: r + rng.range(0.3, 8.0),
                minor: r,
            }),
        }
    }

    fn random_curve(rng: &mut Lcg, near: DVec3) -> Curve {
        let (x, y) = rng.axes();
        let c = near + rng.vec(15.0);
        match (rng.next() * 3.0) as usize {
            0 => line(c, x),
            1 => circle(c, x, y, rng.range(0.5, 20.0)),
            _ => ellipse(c, x, y, rng.range(0.5, 20.0), rng.range(0.5, 20.0)),
        }
    }

    /// Brute force: every sign change of the distance on a dense sampling
    /// must be near a reported transversal hit, and every reported hit must be
    /// on both.
    #[test]
    fn random_pairs_agree_with_dense_sampling() {
        let mut rng = Lcg(31);
        for k in 0..600 {
            let s = random_surface(&mut rng, k);
            let near = match &s {
                Surface::Plane(p) => p.origin,
                Surface::Cylinder(c) => c.frame.origin,
                Surface::Cone(c) => c.frame.origin,
                Surface::Sphere(c) => c.frame.origin,
                Surface::Torus(c) => c.frame.origin,
                Surface::Extrusion(x) => x.frame.origin,
                Surface::Sweep(x) => x.eval(DVec2::ZERO),
                Surface::Bspline(x) => x.point(0, 0),
            };
            let c = random_curve(&mut rng, near);
            let r = curve_surface(&c, &s).unwrap();
            if r.on_surface.is_some() {
                continue;
            }
            verify(&c, &s, &r);
            let (lo, hi) = match c.period() {
                Some(_) => (0.0, TAU),
                None => (-80.0, 80.0),
            };
            let n = 4000;
            let mut prev = signed_distance(&s, c.eval(lo));
            for i in 1..=n {
                let t = lo + (hi - lo) * i as f64 / n as f64;
                let d = signed_distance(&s, c.eval(t));
                if (d < 0.0) != (prev < 0.0) {
                    let t_prev = t - (hi - lo) / n as f64;
                    let found = r.hits.iter().any(|h| {
                        let near = |a: f64, b: f64| match c.period() {
                            Some(p) => {
                                let d = (a - b).rem_euclid(p);
                                d.min(p - d)
                            }
                            None => (a - b).abs(),
                        };
                        near(h.t, t) <= 1.01 * (hi - lo) / n as f64
                            || near(h.t, t_prev) <= 1.01 * (hi - lo) / n as f64
                            || (h.band[0] - 1e-9 <= t && t_prev <= h.band[1] + 1e-9)
                    });
                    assert!(
                        found,
                        "missed crossing near t = {t} of {c:?} with {s:?}: {r:?}"
                    );
                }
                prev = d;
            }
        }
    }

    /// Lines tangent to curved surfaces at random points (in a direction of
    /// non-zero normal curvature), moved off by tiny amounts along the
    /// normal: within the tolerance one tangent contact, outside it on the
    /// concave side two crossings, on the convex side nothing near the point.
    #[test]
    fn near_tangent_lines() {
        let mut rng = Lcg(33);
        for k in 0..400 {
            let s = random_surface(&mut rng, 1 + k % 4);
            let d = s.domain();
            let uv = match s {
                Surface::Cone(c) => {
                    let side = if c.half_angle > 0.0 { 1.0 } else { -1.0 };
                    DVec2::new(rng.range(0.0, TAU), c.apex_v() + side * rng.range(1.0, 5.0))
                }
                _ => DVec2::new(
                    rng.range(0.0, TAU),
                    if d.v[0].is_finite() {
                        rng.range(d.v[0] + 0.2, d.v[1] - 0.2)
                    } else {
                        rng.range(-5.0, 5.0)
                    },
                ),
            };
            let p = s.eval(uv);
            let n = s.normal(uv);
            let [pu, pv] = s.d1(uv);
            // A direction of non-zero normal curvature: along u except on
            // the torus (meridian, curvature 1/r everywhere).
            let t = match s {
                Surface::Torus(_) => pv.normalize(),
                _ => pu.normalize(),
            };
            // The surface bends away from its normal along t (convex) or
            // towards it.
            let [puu, puv, pvv] = s.d2(uv);
            let second = match s {
                Surface::Torus(_) => pvv.dot(n) / pv.length_squared(),
                _ => puu.dot(n) / pu.length_squared(),
            };
            let _ = puv;
            let eps = [0.0, 0.5e-6, -0.5e-6, 1e-3, -1e-3][k % 5];
            let c = line(p + n * eps, t);
            let r = curve_surface(&c, &s).unwrap();
            verify(&c, &s, &r);
            // The chord of the crossings is 2·sqrt(2ε/κ) long.
            let reach = 2.0 * (2.0 * eps.abs().max(1e-6) / second.abs()).sqrt() + 0.01;
            let near: Vec<&CurveSurfaceHit> = r
                .hits
                .iter()
                .filter(|h| h.point.distance(p) < reach)
                .collect();
            if eps.abs() < 1e-6 {
                assert_eq!(near.len(), 1, "{s:?} eps {eps}: {r:?}");
                assert_eq!(near[0].contact, Contact::Tangent, "{s:?}: {r:?}");
            } else if eps * second > 0.0 {
                // Moved to the side the surface bends to: two crossings.
                assert_eq!(near.len(), 2, "{s:?} eps {eps} second {second}: {r:?}");
                assert!(near.iter().all(|h| h.contact == Contact::Transversal));
            } else {
                assert!(near.is_empty(), "{s:?} eps {eps}: {r:?}");
            }
        }
    }

    /// Rigid motions of a configuration move the answer with it.
    #[test]
    fn rigid_motions_move_the_answer() {
        let mut rng = Lcg(32);
        let configs: Vec<(Curve, Surface)> = vec![
            (line(DVec3::new(-9.0, 0.0, 0.0), DVec3::X), torus(5.0, 1.0)),
            (line(DVec3::new(-9.0, 1.0, 2.0), DVec3::X), sphere(3.0)),
            (circle(DVec3::ZERO, DVec3::X, DVec3::Z, 2.0), plane_xy(1.0)),
            (
                ellipse(DVec3::ZERO, DVec3::X, DVec3::Y, 7.0, 3.0),
                torus(5.0, 1.0),
            ),
            (
                circle(DVec3::Z * 2.0, DVec3::X, DVec3::Z, 3.0),
                cone(1.0, 0.5),
            ),
        ];
        for (c, s) in configs {
            let base = curve_surface(&c, &s).unwrap();
            for _ in 0..20 {
                let f = random_frame(&mut rng);
                let (c2, s2) = (
                    super::super::tests::move_curve(&c, &f),
                    super::super::tests::move_surface(&s, &f),
                );
                let r = curve_surface(&c2, &s2).unwrap();
                assert_eq!(r.hits.len(), base.hits.len(), "{c2:?} {s2:?}");
                verify(&c2, &s2, &r);
                for (a, b) in r.hits.iter().zip(&base.hits) {
                    assert!(a.point.distance(f.to_world(b.point)) < 1e-6);
                    assert_eq!(a.contact, b.contact);
                }
            }
        }
        let _ = FRAC_PI_2;
    }
}
