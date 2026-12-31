// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface / surface intersection: coincidence, closed forms, then the
//! general method (docs/design/intersections.md §4–5).

use super::marched::tangent_at;
use super::ssi_analytic::{analytic, coincident, rank};
use super::ssi_extrusion::{as_bspline, Extruded};
use super::ssi_general::general;
use super::ssi_graph::graph;
use super::{
    Aabb, Contact, IsectCurve, IsectError, IsectGeom, IsectPoint, KnownContact, SurfaceSurface,
};
use crate::curve::Curve;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;

/// All intersections of `a` and `b`.
///
/// Exact results (lines, circles, ellipses) are complete and not clipped;
/// general curves are traced inside `region` only (they end where they leave
/// it, [`super::End::Region`]). Transversal curves run along `n_a × n_b`.
pub fn surface_surface(
    a: &Surface,
    b: &Surface,
    region: &Aabb,
) -> Result<SurfaceSurface, IsectError> {
    // Exact results do not depend on the region: they are kept by the two
    // surfaces alone, so that the same pair meets them again in another
    // region (the result's deep check after a boolean, a neighbouring face).
    if !region.is_valid() {
        return Err(IsectError::InvalidRegion);
    }
    let exact_key = cache::key(a, b, None);
    if let Some(hit) = cache::get(exact_key) {
        return hit;
    }
    let key = cache::key(a, b, Some(region));
    if let Some(hit) = cache::get(key) {
        return hit;
    }
    let r = crate::diag::refused(
        module_path!(),
        "surface_surface",
        surface_surface_in(a, b, None, region, &[]),
    );
    // A result cut short by a stop is no result.
    if crate::interrupt::stopped() {
        return Err(IsectError::Stopped);
    }
    cache::put(if exact(&r) { exact_key } else { key }, &r);
    r
}

/// [`surface_surface`] of surfaces that touch along the curves `known`: what
/// they have in common beside these.
pub(crate) fn surface_surface_beside(
    a: &Surface,
    b: &Surface,
    region: &Aabb,
    known: &[KnownContact],
) -> Result<SurfaceSurface, IsectError> {
    if known.is_empty() {
        return surface_surface(a, b, region);
    }
    let mut key = crate::recent::Digest::new();
    key.surface(a);
    key.surface(b);
    key.points(&[region.min, region.max]);
    for k in known {
        k.digest(&mut key);
    }
    let key = key.key();
    if let Some(hit) = cache::get(key) {
        return hit;
    }
    let r = surface_surface_in(a, b, None, region, known);
    let r = if crate::interrupt::stopped() {
        Err(IsectError::Stopped)
    } else {
        cache::put(key, &r);
        r
    };
    crate::diag::refused(module_path!(), "surface_surface_beside", r)
}

/// Whether a result is the same over every region: a coincidence, or
/// curves that are all exact (closed forms are complete, not clipped). An
/// empty result may come from a traced search in the region: not exact.
fn exact(r: &Result<SurfaceSurface, IsectError>) -> bool {
    match r {
        Ok(SurfaceSurface::Coincident(_)) => true,
        Ok(SurfaceSurface::Curves { curves, .. }) => {
            !curves.is_empty()
                && curves
                    .iter()
                    .all(|c| matches!(c.geom, IsectGeom::Exact { .. }))
        }
        Err(_) => false,
    }
}

pub(crate) use cache::forget;

/// Results of recent surface / surface intersections. The same pairs of faces
/// meet again and again: an operation's preview and its OK, the rebuild of the
/// features after an edited one whose faces did not move, the tool booleans of
/// a fillet and its checks. A general (marched) intersection costs milliseconds
/// to seconds; a hit costs a clone. The key is a 128-bit digest of both
/// surfaces' definitions and the region (as the tessellation cache's); the
/// cache holds a bounded number of results and is emptied when full.
mod cache {
    use super::{Aabb, IsectError, SurfaceSurface};
    use crate::surface::Surface;
    use std::collections::HashMap;
    use std::hash::{Hash, Hasher};
    use std::sync::{Mutex, OnceLock};

    type Entry = Result<SurfaceSurface, IsectError>;

    /// Results kept before the cache is emptied.
    const BUDGET: usize = 512;

    fn cache() -> &'static Mutex<HashMap<u128, Entry>> {
        static CACHE: OnceLock<Mutex<HashMap<u128, Entry>>> = OnceLock::new();
        CACHE.get_or_init(Default::default)
    }

    /// The key of a pair of surfaces, in a region or (`None`) for an exact
    /// result valid in every region.
    pub(super) fn key(a: &Surface, b: &Surface, region: Option<&Aabb>) -> u128 {
        let feed = |h: &mut std::collections::hash_map::DefaultHasher| {
            crate::tess::hash_surface(a, h);
            crate::tess::hash_surface(b, h);
            region.is_some().hash(h);
            if let Some(region) = region {
                for v in [region.min, region.max] {
                    v.to_array().map(f64::to_bits).hash(h);
                }
            }
        };
        let mut x = std::collections::hash_map::DefaultHasher::new();
        let mut y = std::collections::hash_map::DefaultHasher::new();
        0x5au8.hash(&mut y);
        feed(&mut x);
        feed(&mut y);
        (u128::from(x.finish()) << 64) | u128::from(y.finish())
    }

    pub(super) fn get(key: u128) -> Option<Entry> {
        cache().lock().ok()?.get(&key).cloned()
    }

    pub(crate) fn forget() {
        // Given back after the lock is.
        let kept = cache().lock().map(|mut c| std::mem::take(&mut *c));
        drop(kept);
    }

    pub(super) fn put(key: u128, r: &Entry) {
        let Ok(mut c) = cache().lock() else {
            return;
        };
        if c.len() >= BUDGET {
            c.clear();
        }
        c.insert(key, r.clone());
    }
}

/// [`surface_surface`] without the log line of a refusal.
///
/// `march`: the surfaces the curves are marched on and kept with, when `a`
/// and `b` are the B-spline forms of extrusions (the same parameters and
/// points; a projection onto a planar curve is far cheaper than one onto a
/// B-spline surface, and a marched curve refines every point it is asked
/// for on both surfaces).
fn surface_surface_in(
    a: &Surface,
    b: &Surface,
    march: Option<[&Surface; 2]>,
    region: &Aabb,
    known: &[KnownContact],
) -> Result<SurfaceSurface, IsectError> {
    if !region.is_valid() {
        return Err(IsectError::InvalidRegion);
    }
    if let Some(mut curves) = super::ssi_revolved::coaxial_sweep(a, b) {
        for c in &mut curves {
            orient(c, a, b);
        }
        return Ok(SurfaceSurface::Curves {
            curves,
            points: Vec::new(),
        });
    }
    let a = &*super::curve_surface::intersectable(a)?;
    let b = &*super::curve_surface::intersectable(b)?;
    if let Some(r) = super::ssi_extrusion::with_extrusion(a, b) {
        match r? {
            Extruded::Exact(mut r) => {
                if let SurfaceSurface::Curves { curves, .. } = &mut r {
                    for c in curves {
                        orient(c, a, b);
                    }
                }
                return Ok(r);
            }
            // No closed form: the exact B-spline form of the extrusions
            // (same parameters and normals) over the region.
            Extruded::General => {
                // Against a cylinder, cone or sphere: solved along the
                // spline's parameter, each point on its ruling in closed
                // form.
                if let Some(r) = super::ssi_extrusion_quadric::extrusion_quadric(a, b, region) {
                    return Ok(r);
                }
                let fa = as_bspline(a, region);
                let fb = as_bspline(b, region);
                if fa.is_none() && fb.is_none() {
                    return Err(IsectError::InvalidSurface(
                        "an extruded spline face has no B-spline form over the region",
                    ));
                }
                return surface_surface_in(
                    fa.as_ref().unwrap_or(a),
                    fb.as_ref().unwrap_or(b),
                    Some([a, b]),
                    region,
                    known,
                );
            }
        }
    }
    let swap = rank(a) > rank(b);
    let (x, y) = if swap { (b, a) } else { (a, b) };
    if let Some(c) = coincident(x, y) {
        return Ok(SurfaceSurface::Coincident(c));
    }
    // A closed form only counts when its geometry fits the model space
    // (nearly special positions give huge conics, inaccurate in f64); lines
    // entirely outside the model space are dropped.
    let exact = analytic(x, y)
        .filter(|r| r.curves.iter().all(fits_model))
        .map(|mut r| {
            r.curves.retain(in_model);
            r
        });
    let (mut curves, points) = match exact {
        Some(r) => (r.curves, r.points),
        None => {
            let [ma, mb] = march.unwrap_or([a, b]);
            let (mx, my) = if swap { (mb, ma) } else { (ma, mb) };
            let quick = known.is_empty().then(|| graph(x, y, [mx, my], region));
            let (marched, points) = match quick.flatten() {
                Some(curves) => (curves, Vec::new()),
                None => {
                    let g = general(x, y, [mx, my], region, known)?;
                    (g.curves, g.points)
                }
            };
            let curves = marched
                .into_iter()
                .map(|m| IsectCurve {
                    geom: IsectGeom::Marched(Box::new(m)),
                    contact: Contact::Transversal,
                })
                .collect();
            let points = points.into_iter().map(|p| (p.point, p.kind)).collect();
            (curves, points)
        }
    };
    for c in &mut curves {
        if let IsectGeom::Marched(m) = &mut c.geom {
            if swap {
                **m = m.swapped().reversed();
            }
        }
        orient(c, a, b);
    }
    let points = points
        .into_iter()
        .map(|(p, kind)| IsectPoint {
            point: p,
            uv_a: a.project(p),
            uv_b: b.project(p),
            kind,
        })
        .collect();
    Ok(SurfaceSurface::Curves { curves, points })
}

fn fits_model(c: &IsectCurve) -> bool {
    let m = tol::MODEL_SIZE;
    match &c.geom {
        IsectGeom::Exact {
            curve: Curve::Circle(k),
            ..
        } => k.radius <= m && k.center.length() <= 2.0 * m,
        IsectGeom::Exact {
            curve: Curve::Ellipse(e),
            ..
        } => e.a.max(e.b) <= m && e.center.length() <= 2.0 * m,
        _ => true,
    }
}

fn in_model(c: &IsectCurve) -> bool {
    match &c.geom {
        IsectGeom::Exact {
            curve: Curve::Line(l),
            ..
        } => l.eval(l.project(DVec3::ZERO)).length() <= 3f64.sqrt() * tol::MODEL_SIZE,
        _ => true,
    }
}

/// Make an exact transversal curve run along `n_a × n_b`.
fn orient(c: &mut IsectCurve, a: &Surface, b: &Surface) {
    if c.contact != Contact::Transversal {
        return;
    }
    let IsectGeom::Exact { curve, range } = &mut c.geom else {
        return;
    };
    let t = match (range[0].is_finite(), range[1].is_finite()) {
        (true, true) => 0.5 * (range[0] + range[1]),
        (true, false) => range[0] + 1.0,
        (false, true) => range[1] - 1.0,
        (false, false) => 0.0,
    };
    let p = curve.eval(t);
    let Some(dir) = tangent_at(a, b, p) else {
        return;
    };
    if curve.d1(t).dot(dir) >= 0.0 {
        return;
    }
    match curve {
        Curve::Line(l) => {
            l.dir = -l.dir;
            *range = [-range[1], -range[0]];
        }
        Curve::Circle(k) => k.y = -k.y,
        Curve::Ellipse(e) => e.y = -e.y,
        Curve::Spline(s) => {
            *s = s.reversed();
            let [lo, hi] = s.domain();
            *range = [lo + hi - range[1], lo + hi - range[0]];
        }
        // Exact curves only.
        Curve::Intersection(_) | Curve::Bspline(_) => {}
    }
}

/// A point of an exact curve parameter range usable for sampling: infinite
/// ends are replaced by `±span`.
#[cfg(test)]
fn sample_range(r: [f64; 2], span: f64) -> [f64; 2] {
    [
        if r[0].is_finite() { r[0] } else { -span },
        if r[1].is_finite() { r[1] } else { span },
    ]
}

#[cfg(test)]
mod tests {
    use super::super::{signed_distance, Coincidence, End, IsectError, MarchedCurve, PointKind};
    use super::*;
    use crate::curve::tests::Lcg;
    use crate::geom::{Frame, Plane};
    use crate::intersect::tests::move_surface;
    use crate::surface::tests::random_frame;
    use crate::surface::{Cone, Cylinder, Sphere, Torus};
    use std::f64::consts::{FRAC_PI_2, PI, TAU};

    fn region() -> Aabb {
        Aabb::around(DVec3::ZERO, 40.0)
    }

    fn plane(o: DVec3, n: DVec3) -> Surface {
        let f = Frame::new(o, n, if n.x.abs() < 0.9 { DVec3::X } else { DVec3::Y }).unwrap();
        Surface::Plane(Plane {
            origin: o,
            x: f.x,
            y: f.y,
        })
    }

    fn frame(o: DVec3, z: DVec3) -> Frame {
        Frame::new(o, z, if z.x.abs() < 0.9 { DVec3::X } else { DVec3::Y }).unwrap()
    }

    fn cyl(o: DVec3, z: DVec3, r: f64) -> Surface {
        Surface::Cylinder(Cylinder {
            frame: frame(o, z),
            radius: r,
        })
    }

    fn cone(o: DVec3, z: DVec3, r: f64, a: f64) -> Surface {
        Surface::Cone(Cone {
            frame: frame(o, z),
            radius: r,
            half_angle: a,
        })
    }

    fn sphere(o: DVec3, r: f64) -> Surface {
        Surface::Sphere(Sphere {
            frame: frame(o, DVec3::Z),
            radius: r,
        })
    }

    fn torus(o: DVec3, z: DVec3, big: f64, small: f64) -> Surface {
        Surface::Torus(Torus {
            frame: frame(o, z),
            major: big,
            minor: small,
        })
    }

    /// Sample points of every curve (dense) and its contact.
    fn samples(r: &SurfaceSurface) -> Vec<(Vec<DVec3>, Contact)> {
        r.curves()
            .iter()
            .map(|c| {
                let [lo, hi] = sample_range(c.range(), 60.0);
                let n = 200;
                let pts = (0..=n)
                    .map(|k| c.eval(lo + (hi - lo) * k as f64 / n as f64))
                    .collect();
                (pts, c.contact)
            })
            .collect()
    }

    /// Every point of every curve, and every point, lies on both surfaces.
    fn verify(a: &Surface, b: &Surface, r: &SurfaceSurface) {
        for c in r.curves() {
            if let IsectGeom::Marched(m) = &c.geom {
                check_marched(a, b, m);
            }
        }
        for (pts, _) in samples(r) {
            for p in pts {
                assert!(p.is_finite());
                let (da, db) = (signed_distance(a, p).abs(), signed_distance(b, p).abs());
                assert!(
                    da <= 2.0 * tol::LINEAR && db <= 2.0 * tol::LINEAR,
                    "{a:?} {b:?}: {p} off by {da} {db}"
                );
            }
        }
        for p in r.points() {
            assert!(signed_distance(a, p.point).abs() <= 2.0 * tol::LINEAR);
            assert!(signed_distance(b, p.point).abs() <= 2.0 * tol::LINEAR);
            assert!(a.eval(p.uv_a).distance(p.point) <= 1e-5);
            assert!(b.eval(p.uv_b).distance(p.point) <= 1e-5);
        }
    }

    fn check_marched(a: &Surface, b: &Surface, m: &MarchedCurve) {
        assert_eq!(m.points.len(), m.uv_a.len());
        assert_eq!(m.points.len(), m.params.len());
        for (i, p) in m.points.iter().enumerate() {
            assert!(
                signed_distance(a, *p).abs() <= tol::LINEAR
                    && signed_distance(b, *p).abs() <= tol::LINEAR,
                "{a:?} {b:?} point {i} of {}: {p} {:?} {:?}",
                m.points.len(),
                m.start,
                m.end
            );
            // Stored parameters evaluate to the point (unwrapped is fine).
            if a.pole_at(*p, 1e-6).is_none() {
                assert!(a.eval(m.uv_a[i]).distance(*p) < 1e-6, "{a:?}");
            }
            if b.pole_at(*p, 1e-6).is_none() {
                assert!(b.eval(m.uv_b[i]).distance(*p) < 1e-6, "{b:?}");
            }
            let near_pole = |s: &Surface, p: DVec3| s.pole_at(p, 1e-2).is_some();
            let pole = near_pole(a, *p)
                || near_pole(b, *p)
                || (i > 0 && (near_pole(a, m.points[i - 1]) || near_pole(b, m.points[i - 1])));
            if i > 0 && !pole {
                // Unwrapped: no jumps of a whole period.
                let ja = (m.uv_a[i] - m.uv_a[i - 1]).abs().max_element();
                let jb = (m.uv_b[i] - m.uv_b[i - 1]).abs().max_element();
                assert!(
                    ja < 3.0 && jb < 3.0,
                    "{a:?} {b:?} at {}: {ja} {jb} {:?} {:?}",
                    m.points[i],
                    m.uv_b[i - 1],
                    m.uv_b[i]
                );
            }
        }
        if m.is_closed() {
            assert_eq!(m.end, End::Closed);
            assert_eq!(m.points.first(), m.points.last(), "{a:?} {b:?}");
        }
        // Orientation along n_a × n_b.
        let mid = 0.5 * m.range()[1];
        if let Some(t) = tangent_at(a, b, m.eval(mid)) {
            assert!(
                m.tangent(mid).dot(t) > 0.9,
                "{a:?} {b:?} {:?}",
                m.tangent(mid).dot(t)
            );
        }
        assert!(m.deviation < 0.05 * m.range()[1].max(1.0));
        // Projection inverts evaluation.
        for k in 1..8 {
            let t = m.range()[1] * k as f64 / 8.0;
            let p = m.eval(t);
            assert!(m.eval(m.project(p)).distance(p) < 1e-6);
            let (ua, ub) = m.uv(t);
            assert!(a.eval(ua).distance(p) < 1e-6 && b.eval(ub).distance(p) < 1e-6);
        }
    }

    fn counts(r: &SurfaceSurface) -> (usize, usize) {
        (r.curves().len(), r.points().len())
    }

    fn run(a: &Surface, b: &Surface) -> SurfaceSurface {
        let r = surface_surface(a, b, &region()).unwrap();
        verify(a, b, &r);
        let s = surface_surface(b, a, &region()).unwrap();
        verify(b, a, &s);
        assert_eq!(counts(&r), counts(&s), "symmetry {a:?} {b:?}");
        r
    }

    fn kinds(r: &SurfaceSurface) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = r
            .curves()
            .iter()
            .map(|c| match (&c.geom, c.contact) {
                (
                    IsectGeom::Exact {
                        curve: Curve::Line(_),
                        ..
                    },
                    Contact::Tangent,
                ) => "line~",
                (
                    IsectGeom::Exact {
                        curve: Curve::Line(_),
                        ..
                    },
                    _,
                ) => "line",
                (
                    IsectGeom::Exact {
                        curve: Curve::Circle(_),
                        ..
                    },
                    Contact::Tangent,
                ) => "circle~",
                (
                    IsectGeom::Exact {
                        curve: Curve::Circle(_),
                        ..
                    },
                    _,
                ) => "circle",
                (
                    IsectGeom::Exact {
                        curve: Curve::Ellipse(_),
                        ..
                    },
                    _,
                ) => "ellipse",
                (IsectGeom::Marched(m), _) if m.is_closed() => "loop",
                (IsectGeom::Marched(_), _) => "branch",
                (
                    IsectGeom::Exact {
                        curve: Curve::Spline(_),
                        ..
                    },
                    _,
                ) => "spline",
                (
                    IsectGeom::Exact {
                        curve: Curve::Intersection(_) | Curve::Bspline(_),
                        ..
                    },
                    _,
                ) => unreachable!("exact results are analytic curves"),
            })
            .collect();
        v.extend(r.points().iter().map(|p| match p.kind {
            PointKind::Isolated => "point",
            PointKind::Junction => "junction",
        }));
        v.sort();
        v
    }

    const O: DVec3 = DVec3::ZERO;
    const Z: DVec3 = DVec3::Z;
    const X: DVec3 = DVec3::X;
    const Y: DVec3 = DVec3::Y;

    #[test]
    fn coincident_surfaces() {
        let p = plane(Z, Z);
        let q = Surface::Plane(Plane {
            origin: Z + X * 3.0,
            x: Y,
            y: X,
        });
        assert_eq!(
            surface_surface(&p, &q, &region()).unwrap(),
            SurfaceSurface::Coincident(Coincidence::Opposite)
        );
        let c = cyl(O, Z, 2.0);
        let d = cyl(Z * 5.0, -Z, 2.0 + 1e-7);
        assert_eq!(
            surface_surface(&c, &d, &region()).unwrap(),
            SurfaceSurface::Coincident(Coincidence::Same)
        );
        let s = sphere(X, 2.0);
        assert!(matches!(
            surface_surface(&s, &sphere(X, 2.0), &region()).unwrap(),
            SurfaceSurface::Coincident(_)
        ));
        let k = cone(O, Z, 1.0, 0.5);
        let k2 = cone(Z * 2.0, Z, 1.0 + 2.0 * 0.5f64.tan(), 0.5);
        assert!(matches!(
            surface_surface(&k, &k2, &region()).unwrap(),
            SurfaceSurface::Coincident(_)
        ));
        // Same apex, opposite nappes: only the apex.
        let k3 = cone(k.clone_apex(), -Z, 0.0, 0.5);
        assert_eq!(kinds(&run(&k, &k3)), ["point"]);
        let t = torus(O, Z, 5.0, 1.0);
        assert!(matches!(
            surface_surface(&t, &torus(O, -Z, 5.0, 1.0), &region()).unwrap(),
            SurfaceSurface::Coincident(_)
        ));
    }

    trait Apex {
        fn clone_apex(&self) -> DVec3;
    }
    impl Apex for Surface {
        fn clone_apex(&self) -> DVec3 {
            match self {
                Surface::Cone(c) => c.apex(),
                _ => DVec3::ZERO,
            }
        }
    }

    #[test]
    fn plane_pairs() {
        assert_eq!(kinds(&run(&plane(O, Z), &plane(X, X))), ["line"]);
        assert!(kinds(&run(&plane(O, Z), &plane(Z, Z))).is_empty());
        // Nearly parallel (beyond ANGULAR): a line far away but exact.
        let tilt = DVec3::new(1e-7, 0.0, 1.0).normalize();
        assert_eq!(kinds(&run(&plane(O, Z), &plane(Z * 1e-6, tilt))), ["line"]);
        // Cylinder: perpendicular (circle), oblique (ellipse), parallel
        // (two lines, tangent line, nothing).
        let c = cyl(O, Z, 2.0);
        assert_eq!(kinds(&run(&plane(Z, Z), &c)), ["circle"]);
        assert_eq!(
            kinds(&run(&plane(Z, DVec3::new(0.3, 0.2, 1.0).normalize()), &c)),
            ["ellipse"]
        );
        assert_eq!(kinds(&run(&plane(X, X), &c)), ["line", "line"]);
        assert_eq!(kinds(&run(&plane(X * 2.0, X), &c)), ["line~"]);
        assert_eq!(kinds(&run(&plane(X * (2.0 + 0.5e-6), -X), &c)), ["line~"]);
        assert!(kinds(&run(&plane(X * 2.1, X), &c)).is_empty());
        // Sphere: circle, tangent point, nothing.
        let s = sphere(Z, 3.0);
        assert_eq!(
            kinds(&run(&plane(Z * 2.0, DVec3::new(0.0, 0.6, 0.8)), &s)),
            ["circle"]
        );
        assert_eq!(kinds(&run(&plane(Z * 4.0, Z), &s)), ["point"]);
        assert!(kinds(&run(&plane(Z * 4.1, Z), &s)).is_empty());
        // Torus: perpendicular (two circles, tangent circle), through the
        // axis (two tube circles), bitangent (Villarceau circles).
        let t = torus(O, Z, 5.0, 2.0);
        assert_eq!(kinds(&run(&plane(Z, Z), &t)), ["circle", "circle"]);
        assert_eq!(kinds(&run(&plane(Z * 2.0, Z), &t)), ["circle~"]);
        assert_eq!(kinds(&run(&plane(O, X), &t)), ["circle", "circle"]);
        let th = (2.0f64 / 5.0).asin();
        let n = DVec3::new(0.0, -th.sin(), th.cos());
        assert_eq!(
            kinds(&run(&plane(O, n), &t)),
            ["circle", "circle", "junction", "junction"]
        );
    }

    #[test]
    fn plane_cone_sections() {
        let k = cone(O, Z, 0.0, 0.5);
        // Perpendicular: circle; through the apex perpendicular: point.
        assert_eq!(kinds(&run(&plane(Z * 3.0, Z), &k)), ["circle"]);
        assert_eq!(kinds(&run(&plane(O, Z), &k)), ["point"]);
        assert!(kinds(&run(&plane(-Z, Z), &k)).is_empty());
        // Oblique, cutting every generator: ellipse; on the other nappe:
        // nothing.
        let n = DVec3::new(0.3, 0.0, 1.0).normalize();
        assert_eq!(kinds(&run(&plane(Z * 3.0, n), &k)), ["ellipse"]);
        assert!(kinds(&run(&plane(-Z * 3.0, n), &k)).is_empty());
        // Through the apex: two rays, one tangent ray, the apex only.
        assert_eq!(kinds(&run(&plane(O, X), &k)), ["junction", "line", "line"]);
        let a: f64 = 0.5;
        let tangent_n = DVec3::new(a.cos(), 0.0, -a.sin());
        assert_eq!(kinds(&run(&plane(O, tangent_n), &k)), ["junction", "line~"]);
        let steep = DVec3::new(0.2, 0.0, 1.0).normalize();
        assert_eq!(kinds(&run(&plane(O, steep), &k)), ["point"]);
        // Parabola and hyperbola: traced inside the region.
        let parab = plane(-X * 2.0, tangent_n);
        assert!(kinds(&run(&plane(X * 2.0, tangent_n), &k)).is_empty());
        let r = run(&parab, &k);
        assert_eq!(kinds(&r), ["branch"]);
        let hyp = plane(X * 2.0, X);
        let r = run(&hyp, &k);
        assert_eq!(kinds(&r), ["branch"]);
        if let IsectGeom::Marched(m) = &r.curves()[0].geom {
            assert_eq!((m.start, m.end), (End::Region, End::Region));
        }
        // A truncated cone opening downwards.
        let k2 = cone(Z * 2.0, Z, 3.0, -0.4);
        assert_eq!(kinds(&run(&plane(Z, Z), &k2)), ["circle"]);
        assert_eq!(
            kinds(&run(&plane(Z, DVec3::new(0.2, 0.1, 1.0).normalize()), &k2)),
            ["ellipse"]
        );
    }

    #[test]
    fn coaxial_pairs() {
        let c = cyl(O, Z, 2.0);
        assert!(kinds(&run(&c, &cyl(X * 1e-7, Z, 3.0))).is_empty());
        assert_eq!(kinds(&run(&c, &cone(O, Z, 1.0, 0.5))), ["circle"]);
        assert_eq!(kinds(&run(&c, &sphere(Z * 3.0, 2.5))), ["circle", "circle"]);
        assert_eq!(kinds(&run(&c, &sphere(Z * 3.0, 2.0))), ["circle~"]);
        assert_eq!(
            kinds(&run(&c, &torus(Z, Z, 5.0, 3.5))),
            ["circle", "circle"]
        );
        assert_eq!(kinds(&run(&c, &torus(Z, Z, 5.0, 3.0))), ["circle~"]);
        assert_eq!(kinds(&run(&c, &torus(Z, -Z, 4.0, 2.0))), ["circle~"]);
        assert_eq!(kinds(&run(&c, &torus(Z, -Z, 1.0 + 0.5, 0.5))), ["circle~"]);
        // Cones: different apexes; same apex (point).
        let k = cone(O, Z, 0.0, 0.5);
        assert_eq!(kinds(&run(&k, &cone(Z * 4.0, -Z, 0.0, 0.3))), ["circle"]);
        assert_eq!(kinds(&run(&k, &cone(O, Z, 0.0, 0.3))), ["point"]);
        // Sphere inscribed in a cone: tangent circle; apex on a sphere.
        let r = 2.0;
        let d = r / 0.5f64.sin();
        assert_eq!(kinds(&run(&k, &sphere(Z * d, r))), ["circle~"]);
        assert_eq!(kinds(&run(&k, &sphere(Z * 2.0, 2.0))).len(), 2);
        // Spheres: circle, external and internal tangency, concentric.
        let s = sphere(O, 3.0);
        assert_eq!(
            kinds(&run(&s, &sphere(DVec3::new(1.0, 2.0, 2.0), 2.0))),
            ["circle"]
        );
        assert_eq!(kinds(&run(&s, &sphere(X * 5.0, 2.0))), ["point"]);
        assert_eq!(kinds(&run(&s, &sphere(X * 1.0, 2.0))), ["point"]);
        assert!(kinds(&run(&s, &sphere(O, 2.0))).is_empty());
        assert!(kinds(&run(&s, &sphere(X * 9.0, 2.0))).is_empty());
        // Sphere on the torus axis: up to four circles.
        let t = torus(O, Z, 5.0, 2.0);
        assert_eq!(kinds(&run(&s, &t)), ["circle~"]);
        assert_eq!(kinds(&run(&sphere(O, 4.0), &t)), ["circle", "circle"]);
        assert_eq!(kinds(&run(&sphere(O, 5.0), &t)), ["circle", "circle"]);
        assert_eq!(kinds(&run(&sphere(O, 7.0), &t)), ["circle~"]);
        assert_eq!(kinds(&run(&sphere(Z * 1.5, 5.0), &t)).len(), 2);
        // Coaxial tori.
        assert_eq!(
            kinds(&run(&t, &torus(Z * 2.0, Z, 5.0, 2.0))),
            ["circle", "circle"]
        );
        assert_eq!(kinds(&run(&t, &torus(O, Z, 9.0, 2.0))), ["circle~"]);
    }

    #[test]
    fn cylinder_and_cone_special_positions() {
        let c = cyl(O, Z, 2.0);
        // Parallel axes: two lines, a tangent line (outside and inside),
        // nothing.
        assert_eq!(kinds(&run(&c, &cyl(X * 3.0, Z, 2.0))), ["line", "line"]);
        assert_eq!(kinds(&run(&c, &cyl(X * 3.0, -Z, 1.0))), ["line~"]);
        assert_eq!(kinds(&run(&c, &cyl(X * 1.0, Z, 1.0))), ["line~"]);
        assert!(kinds(&run(&c, &cyl(X * 5.0, Z, 1.0))).is_empty());
        // Equal radii, crossing axes: two ellipses through two junctions.
        assert_eq!(
            kinds(&run(&c, &cyl(O, X, 2.0))),
            ["ellipse", "ellipse", "junction", "junction"]
        );
        assert_eq!(
            kinds(&run(
                &c,
                &cyl(Z * 3.0, DVec3::new(1.0, 0.0, 0.5).normalize(), 2.0)
            )),
            ["ellipse", "ellipse", "junction", "junction"]
        );
        // Cones with a common apex: two rays, one tangent ray, the apex.
        let k = cone(O, Z, 0.0, 0.5);
        assert_eq!(
            kinds(&run(&k, &cone(O, X, 0.0, 1.2))),
            ["junction", "line", "line"]
        );
        let tilt = DVec3::new(0.9f64.sin(), 0.0, 0.9f64.cos());
        assert_eq!(
            kinds(&run(&k, &cone(O, tilt, 0.0, 0.4))),
            ["junction", "line~"]
        );
        assert_eq!(kinds(&run(&k, &cone(O, X, 0.0, 0.3))), ["point"]);
        // A sphere of the tube radius on the core circle.
        let t = torus(O, Z, 5.0, 1.0);
        assert_eq!(kinds(&run(&sphere(Y * 5.0, 1.0), &t)), ["circle~"]);
    }

    #[test]
    fn general_pairs() {
        let c = cyl(O, Z, 3.0);
        // A thinner cylinder through a thicker one: two loops.
        assert_eq!(kinds(&run(&c, &cyl(O, X, 1.5))), ["loop", "loop"]);
        // Offset: still inside (two loops), partly outside (one loop).
        assert_eq!(kinds(&run(&c, &cyl(Y * 1.0, X, 1.5))), ["loop", "loop"]);
        assert_eq!(kinds(&run(&c, &cyl(Y * 2.5, X, 1.5))), ["loop"]);
        // Sphere off the axis of a cylinder, torus, cone.
        assert_eq!(kinds(&run(&c, &sphere(X * 3.0, 1.0))), ["loop"]);
        assert_eq!(
            kinds(&run(
                &sphere(DVec3::new(5.0, 0.0, 1.0), 1.0),
                &torus(O, Z, 5.0, 1.0)
            )),
            ["loop"]
        );
        // Internally tangent to the tube ball at (6, 0, 0): a figure eight
        // through a junction.
        assert_eq!(
            kinds(&run(&sphere(X * 4.0, 2.0), &torus(O, Z, 5.0, 1.0))),
            ["branch", "branch", "junction"]
        );
        assert_eq!(
            kinds(&run(
                &cone(O, Z, 0.0, 0.5),
                &sphere(DVec3::new(3.0, 0.0, 5.0), 1.5)
            )),
            ["loop"]
        );
        // Plane and torus in general position.
        let t = torus(O, Z, 5.0, 2.0);
        let n = DVec3::new(0.05, 0.05, 1.0).normalize();
        assert_eq!(kinds(&run(&plane(Z * 0.5, n), &t)), ["loop", "loop"]);
        // Tilted more, the plane leaves the tube on one side: one loop.
        let n = DVec3::new(0.2, 0.3, 1.0).normalize();
        assert_eq!(kinds(&run(&plane(Z * 0.5, n), &t)), ["loop"]);
        // Spiric section: a plane parallel to the axis cutting the tube twice.
        assert_eq!(kinds(&run(&plane(X * 6.0, X), &t)), ["loop"]);
        assert_eq!(kinds(&run(&plane(X * 4.0, X), &t)), ["loop"]);
        assert_eq!(kinds(&run(&plane(X * 1.0, X), &t)), ["loop", "loop"]);
        // Tangent to the inner equator: two loops through a junction.
        assert_eq!(
            kinds(&run(&plane(X * 3.0, X), &t)),
            ["branch", "branch", "junction"]
        );
        // Tangent to the outer equator: an isolated point.
        assert_eq!(kinds(&run(&plane(X * 7.0, X), &t)), ["point"]);
        // Cone through a cylinder, cylinder through a torus, two tori.
        assert_eq!(kinds(&run(&cyl(Y * 5.0, X, 1.0), &t)), ["loop", "loop"]);
        assert!(!kinds(&run(&torus(X * 5.0, Y, 2.0, 1.0), &t)).is_empty());
        // Tori whose tubes stay apart.
        assert!(kinds(&run(&torus(X * 5.0, Y, 5.0, 1.0), &t)).is_empty());
        assert_eq!(
            kinds(&run(&cone(O, X, 1.0, 0.3), &cyl(O, Z, 1.5))),
            ["loop", "loop"]
        );
        assert!(!kinds(&run(&cone(X * 5.0, Z, 0.5, 0.2), &t)).is_empty());
    }

    #[test]
    fn general_tangent_positions() {
        // Perpendicular cylinders touching from outside: an isolated point.
        let c = cyl(O, Z, 2.0);
        assert_eq!(kinds(&run(&c, &cyl(Y * 3.0, X, 1.0))), ["point"]);
        // Sphere touching a torus from outside off the axis: a point.
        let t = torus(O, Z, 5.0, 1.0);
        assert_eq!(
            kinds(&run(&sphere(DVec3::new(0.0, 5.0, 3.0), 2.0), &t)),
            ["point"]
        );
        // A cylinder tangent internally to another at a point while
        // crossing: a figure-eight with a junction (axes skew, radii differ).
        let r = run(&c, &cyl(Y * 1.0, X, 1.0));
        let k = kinds(&r);
        assert!(k.contains(&"junction"), "{k:?}");
    }

    #[test]
    fn rigid_motions_and_symmetry() {
        let mut rng = Lcg(51);
        let configs = [
            (cyl(O, Z, 3.0), cyl(O, X, 1.5)),
            (
                plane(Z * 0.5, DVec3::new(0.2, 0.3, 1.0).normalize()),
                torus(O, Z, 5.0, 2.0),
            ),
            (sphere(X * 4.0, 2.0), torus(O, Z, 5.0, 1.0)),
            (
                plane(Z * 3.0, DVec3::new(0.3, 0.0, 1.0).normalize()),
                cone(O, Z, 0.0, 0.5),
            ),
            (cyl(O, Z, 2.0), cyl(O, X, 2.0)),
            (sphere(O, 3.0), sphere(DVec3::new(1.0, 2.0, 2.0), 2.0)),
        ];
        for (a, b) in configs {
            let base = run(&a, &b);
            for _ in 0..4 {
                let mut f = random_frame(&mut rng);
                f.origin *= 0.2;
                let (a2, b2) = (move_surface(&a, &f), move_surface(&b, &f));
                let reg = Aabb::around(f.origin, 40.0);
                let r = surface_surface(&a2, &b2, &reg).unwrap();
                verify(&a2, &b2, &r);
                assert_eq!(kinds(&r), kinds(&base), "{a2:?} {b2:?}");
                // Moved curves pass through the moved points.
                for (pts, _) in samples(&base) {
                    let p = f.to_world(pts[pts.len() / 3]);
                    assert!(
                        r.curves().iter().any(|c| near_curve(c, p) < 1e-5),
                        "{a2:?} {b2:?}"
                    );
                }
            }
        }
    }

    fn near_curve(c: &IsectCurve, p: DVec3) -> f64 {
        match &c.geom {
            IsectGeom::Exact { curve, range } => {
                let r = sample_range(*range, 1e3);
                curve
                    .closest(p)
                    .1
                    .distance(p)
                    .max(if curve.period().is_some() {
                        0.0
                    } else {
                        let t = curve.project(p);
                        (r[0] - t).max(t - r[1]).max(0.0)
                    })
            }
            IsectGeom::Marched(m) => m.eval(m.project(p)).distance(p),
        }
    }

    fn random_surface(rng: &mut Lcg, k: usize) -> Surface {
        let mut f = random_frame(rng);
        f.origin *= 0.1;
        let r = rng.range(1.0, 6.0);
        match k % 5 {
            0 => Surface::Plane(Plane {
                origin: f.origin,
                x: f.x,
                y: f.y,
            }),
            1 => Surface::Cylinder(Cylinder {
                frame: f,
                radius: r,
            }),
            2 => Surface::Cone(Cone {
                frame: f,
                radius: if k % 3 == 0 { 0.0 } else { r },
                half_angle: rng.range(0.2, 1.1) * if k % 2 == 0 { 1.0 } else { -1.0 },
            }),
            3 => Surface::Sphere(Sphere {
                frame: f,
                radius: r,
            }),
            _ => Surface::Torus(Torus {
                frame: f,
                major: r + rng.range(1.0, 5.0),
                minor: r,
            }),
        }
    }

    /// No missed loops: points of a dense grid on `a` that are very close to
    /// `b`, refined onto both, lie on some returned curve or point. Returns
    /// the number of points checked.
    fn assert_complete(
        a: &Surface,
        b: &Surface,
        reg: &Aabb,
        r: &SurfaceSurface,
        n: usize,
    ) -> usize {
        let mut checked = 0;
        let d = a.domain();
        let c = reg.center();
        let h = 0.5 * (reg.max - reg.min).max_element();
        for i in 0..n {
            for j in 0..n {
                let span = |r: [f64; 2], mid: f64| {
                    if r[0].is_finite() {
                        r
                    } else {
                        [mid - 2.0 * h, mid + 2.0 * h]
                    }
                };
                let mid = a.project(c);
                let (du, dv) = (span(d.u, mid.x), span(d.v, mid.y));
                let uv = glam::DVec2::new(
                    du[0] + (du[1] - du[0]) * (i as f64 + 0.5) / n as f64,
                    dv[0] + (dv[1] - dv[0]) * (j as f64 + 0.5) / n as f64,
                );
                let p = a.eval(uv);
                if !reg.contains(p, -0.05 * h) || signed_distance(b, p).abs() > 0.02 {
                    continue;
                }
                let Some(q) = super::super::refine_point(a, b, p, None) else {
                    continue;
                };
                if q.distance(p) > 0.1 || !reg.contains(q, -0.05 * h) {
                    continue;
                }
                checked += 1;
                let dist = r
                    .curves()
                    .iter()
                    .map(|c| near_curve(c, q))
                    .chain(r.points().iter().map(|x| x.point.distance(q)))
                    .fold(f64::INFINITY, f64::min);
                assert!(
                    dist < 1e-4,
                    "missed {q} ({dist}) for {a:?} {b:?}: {:?}",
                    kinds(r)
                );
            }
        }
        checked
    }

    #[test]
    fn completeness_against_dense_sampling() {
        let mut rng = Lcg(52);
        let reg = Aabb::around(O, 12.0);
        let mut checked = 0;
        for k in 0..100 {
            let a = random_surface(&mut rng, k);
            let b = random_surface(&mut rng, k / 5 + 1);
            let r = match surface_surface(&a, &b, &reg) {
                Ok(SurfaceSurface::Coincident(_)) => continue,
                Ok(r) => r,
                Err(e) => panic!("{a:?} {b:?}: {e}"),
            };
            verify(&a, &b, &r);
            checked += assert_complete(&a, &b, &reg, &r, 100);
            checked += assert_complete(&b, &a, &reg, &r, 100);
        }
        assert!(checked > 500, "{checked}");
        let _ = (FRAC_PI_2, PI, TAU);
    }

    /// Surfaces built tangent to each other at a point, then moved apart or
    /// into each other by tiny amounts: the result is either verified and
    /// complete, or an explicit `Uncertain` error — never wrong, never a
    /// panic.
    #[test]
    fn near_tangent_configurations() {
        let mut rng = Lcg(53);
        let mut uncertain = 0;
        let mut total = 0;
        for k in 0..120 {
            let a = random_surface(&mut rng, 1 + k % 4);
            let d = a.domain();
            let uv = glam::DVec2::new(
                rng.range(0.0, TAU),
                if d.v[0].is_finite() {
                    rng.range(d.v[0] + 0.1, d.v[1] - 0.1)
                } else {
                    rng.range(-3.0, 3.0)
                },
            );
            let uv = if let Surface::Cone(c) = &a {
                let apex = c.apex_v();
                let side = if c.half_angle > 0.0 { 1.0 } else { -1.0 };
                glam::DVec2::new(uv.x, apex + side * rng.range(1.0, 4.0))
            } else {
                uv
            };
            let p = a.eval(uv);
            let n = a.normal(uv);
            let delta = [0.0, 1e-7, -1e-7, 1e-5, -1e-5, 1e-3, -1e-3][k % 7];
            let side = if (k / 7) % 2 == 0 { 1.0 } else { -1.0 };
            let radius = rng.range(0.5, 8.0);
            let t = any_perp_test(n);
            let b = match (k / 14) % 3 {
                0 => plane(p + n * delta, n),
                1 => sphere(p + n * side * (radius + delta), radius),
                _ => cyl(p + n * side * (radius + delta), t, radius),
            };
            let reg = Aabb::around(p, 6.0);
            total += 1;
            match surface_surface(&a, &b, &reg) {
                Ok(SurfaceSurface::Coincident(_)) => {}
                Ok(r) => {
                    verify(&a, &b, &r);
                    assert_complete(&a, &b, &reg, &r, 80);
                    assert_complete(&b, &a, &reg, &r, 80);
                }
                Err(IsectError::Uncertain { reason, .. }) => {
                    eprintln!("undecided: {reason} for {a:?} {b:?}");
                    uncertain += 1
                }
                Err(e) => panic!("{a:?} {b:?}: {e}"),
            }
        }
        assert!(uncertain * 20 <= total, "{uncertain} of {total} undecided");
    }

    /// Nearly special positions just outside the tolerances of the closed
    /// forms: tangency along (almost) a whole curve. Either a verified answer
    /// or `Uncertain`.
    #[test]
    fn almost_special_positions() {
        let reg = Aabb::around(O, 10.0);
        let cases = [
            // A sphere inscribed in a cylinder, slightly off the axis.
            (cyl(O, Z, 2.0), sphere(X * 3e-6, 2.0)),
            (cyl(O, Z, 2.0), sphere(X * 3e-6, 2.0 - 1e-5)),
            // Equal cylinders with axes crossing at a small distance.
            (cyl(O, Z, 2.0), cyl(Y * 3e-6, X, 2.0)),
            (cyl(O, Z, 2.0), cyl(O, X, 2.0 + 3e-6)),
            // Almost coaxial cylinder and cone.
            (cyl(O, Z, 2.0), cone(X * 3e-6, Z, 1.0, 0.5)),
            // A plane almost bitangent to a torus.
            (
                plane(O, DVec3::new(0.0, -(0.4f64).sin(), (0.4f64).cos())),
                torus(O, Z, 5.0, 2.0),
            ),
            // Almost the tube sphere of a torus.
            (sphere(Y * 5.0 + Z * 3e-6, 1.0), torus(O, Z, 5.0, 1.0)),
            // Almost parallel cylinders.
            (
                cyl(O, Z, 2.0),
                cyl(X * 3.0, DVec3::new(1e-7, 0.0, 1.0).normalize(), 2.0),
            ),
        ];
        for (a, b) in cases {
            match surface_surface(&a, &b, &reg) {
                Ok(r) => {
                    verify(&a, &b, &r);
                    assert_complete(&a, &b, &reg, &r, 80);
                }
                Err(IsectError::Uncertain { .. }) => {}
                Err(e) => panic!("{a:?} {b:?}: {e}"),
            }
        }
    }

    fn any_perp_test(n: DVec3) -> DVec3 {
        let h = if n.x.abs() < 0.6 { X } else { Y };
        h.reject_from_normalized(n).normalize()
    }

    #[test]
    fn invalid_inputs() {
        let bad = Surface::Torus(Torus {
            frame: Frame::WORLD,
            major: 1.0,
            minor: 2.0,
        });
        assert!(surface_surface(&bad, &plane(O, Z), &region()).is_err());
        let reg = Aabb {
            min: DVec3::ONE,
            max: DVec3::ZERO,
        };
        assert!(surface_surface(&plane(O, Z), &plane(O, X), &reg).is_err());
    }
}
