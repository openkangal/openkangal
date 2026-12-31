// SPDX-License-Identifier: AGPL-3.0-or-later
//! Intersections with B-spline surfaces and curves
//! (docs/design/nurbs-face.md §4).

use super::*;
use crate::bspline::tests_surf::{sample_block, wavy};
use crate::bspline::BsplineSurface;
use crate::curve::{Curve, Line};
use crate::geom::{Frame, Plane};
use crate::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use crate::tol;
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// The dome-and-saddle top of the sample block: over `[0, 20] × [0, 16]`,
/// heights between 6 and 11.
fn dome() -> Arc<BsplineSurface> {
    match &sample_block().faces[5].surface {
        Surface::Bspline(b) => b.clone(),
        _ => unreachable!(),
    }
}

fn region() -> Aabb {
    Aabb::new(DVec3::new(-5.0, -5.0, -5.0), DVec3::new(25.0, 25.0, 25.0))
}

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::WORLD
    }
}

/// A free-form wall across the dome: `x` along `u`, `z` along `v`, `y`
/// wavering around 8.
fn wall() -> BsplineSurface {
    let mut pts = Vec::new();
    for i in 0..4 {
        for j in 0..3 {
            let y = 8.0 + [1.5, -2.0, 2.5, -1.0][i] + 0.7 * j as f64;
            pts.push(DVec3::new(-2.0 + 8.0 * i as f64, y, 15.0 * j as f64 / 2.0));
        }
    }
    let ku = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let kv = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    BsplineSurface::new([3, 2], [ku, kv], [4, 3], pts, None).unwrap()
}

/// Every curve point lies on both surfaces, and every crossing of the two
/// surfaces seen on a grid of `a`'s parameters is near a curve.
fn verify(a: &Surface, b: &Surface, r: &SurfaceSurface, curves_at_least: usize) {
    let curves = r.curves();
    assert!(curves.len() >= curves_at_least, "{} curves", curves.len());
    let mut pts = Vec::new();
    for c in curves {
        let [t0, t1] = c.range();
        for k in 0..=200 {
            let p = c.eval(t0 + (t1 - t0) * k as f64 / 200.0);
            assert!(
                a.distance(p) <= 10.0 * tol::LINEAR,
                "{p}: {}",
                a.distance(p)
            );
            assert!(
                b.distance(p) <= 10.0 * tol::LINEAR,
                "{p}: {}",
                b.distance(p)
            );
            pts.push(p);
        }
    }
    let d = a.domain();
    let n = 60;
    let uv = |i: usize, j: usize| {
        DVec2::new(
            d.u[0] + (d.u[1] - d.u[0]) * i as f64 / n as f64,
            d.v[0] + (d.v[1] - d.v[0]) * j as f64 / n as f64,
        )
    };
    for i in 0..n {
        for j in 0..=n {
            let (p, q) = (a.eval(uv(i, j)), a.eval(uv(i + 1, j)));
            let (fp, fq) = (signed_distance(b, p), signed_distance(b, q));
            if fp * fq < 0.0 && fp.abs().min(fq.abs()) > 1e-3 {
                let mid = p.lerp(q, fp / (fp - fq));
                let near = pts
                    .iter()
                    .map(|c| c.distance(mid))
                    .fold(f64::INFINITY, f64::min);
                assert!(
                    near <= p.distance(q) + 0.2,
                    "crossing near {mid} missed ({near})"
                );
            }
        }
    }
}

#[test]
fn nurbs_against_planes() {
    let a = Surface::Bspline(dome());
    for (o, x, y) in [
        (DVec3::new(0.0, 0.0, 8.5), DVec3::X, DVec3::Y),
        (DVec3::new(10.0, 0.0, 0.0), DVec3::Y, DVec3::Z),
        (
            DVec3::new(0.0, 5.0, 0.0),
            DVec3::new(1.0, 0.3, 0.0).normalize(),
            DVec3::Z,
        ),
    ] {
        let b = Surface::Plane(Plane { origin: o, x, y });
        let r = surface_surface(&a, &b, &region()).unwrap();
        verify(&a, &b, &r, 1);
        // The same with the arguments swapped.
        let r = surface_surface(&b, &a, &region()).unwrap();
        verify(&a, &b, &r, 1);
    }
}

#[test]
fn nurbs_against_quadrics_and_torus() {
    let a = Surface::Bspline(dome());
    let cases = [
        Surface::Cylinder(Cylinder {
            frame: at(10.0, 8.0, 0.0),
            radius: 5.0,
        }),
        Surface::Cylinder(Cylinder {
            frame: Frame::new(DVec3::new(0.0, 8.0, 9.0), DVec3::X, DVec3::Y).unwrap(),
            radius: 2.0,
        }),
        Surface::Cone(Cone {
            frame: at(10.0, 8.0, 0.0),
            radius: 1.0,
            half_angle: 0.5,
        }),
        Surface::Sphere(Sphere {
            frame: at(10.0, 8.0, 8.0),
            radius: 4.0,
        }),
        Surface::Torus(Torus {
            frame: at(10.0, 8.0, 8.5),
            major: 5.0,
            minor: 1.5,
        }),
    ];
    for b in cases {
        let r = surface_surface(&a, &b, &region()).unwrap();
        verify(&a, &b, &r, 1);
    }
}

#[test]
fn nurbs_against_nurbs() {
    let a = Surface::Bspline(dome());
    let b = Surface::Bspline(Arc::new(wall()));
    let r = surface_surface(&a, &b, &region()).unwrap();
    verify(&a, &b, &r, 1);
    verify(&b, &a, &r, 1);
    // A surface against itself, and against its reversed copy.
    let r = surface_surface(&a, &a.clone(), &region()).unwrap();
    assert_eq!(r, SurfaceSurface::Coincident(Coincidence::Same));
    let flipped = Surface::Bspline(Arc::new(dome().reversed(1)));
    let r = surface_surface(&a, &flipped, &region()).unwrap();
    assert_eq!(r, SurfaceSurface::Coincident(Coincidence::Opposite));
}

/// The sheet `z = x² / 80 + lean (x + 7.5) y` over x in `[0, 80]` and y in
/// `ys`.
fn sheet(ys: [f64; 2], lean: f64) -> Surface {
    let mut pts = Vec::new();
    for (x, z) in [(0.0, 0.0), (40.0, 0.0), (80.0, 80.0)] {
        pts.extend(ys.map(|y| DVec3::new(x, y, z + lean * (x + 7.5) * y)));
    }
    let ku = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let kv = vec![0.0, 0.0, 1.0, 1.0];
    let made = BsplineSurface::new([2, 1], [ku, kv], [3, 2], pts, None);
    Surface::Bspline(Arc::new(made.unwrap()))
}

/// Two sheets that share an edge and lean apart from it. Past the end of the
/// edge, where the surfaces go on a little, they are tangent at x = -7.5: the
/// curve is followed up to there, however slowly they part.
#[test]
fn a_shared_edge_with_a_tangent_place_past_its_end() {
    let (a, b) = (sheet([-20.0, 0.0], 0.0), sheet([0.0, 20.0], 0.006));
    let region = Aabb::new(DVec3::new(-10.0, -21.0, -1.0), DVec3::new(81.0, 21.0, 95.0));
    for (a, b) in [(&a, &b), (&b, &a)] {
        let r = surface_surface(a, b, &region).unwrap();
        verify(a, b, &r, 1);
        let mut ends = [f64::INFINITY, f64::NEG_INFINITY];
        for c in r.curves() {
            let [t0, t1] = c.range();
            let points = (0..=400).map(|k| c.eval(t0 + (t1 - t0) * f64::from(k) / 400.0));
            for p in points.filter(|p| p.y.abs() < 1e-3) {
                ends = [ends[0].min(p.x), ends[1].max(p.x)];
            }
        }
        assert!(ends[0] < 0.01 && ends[1] > 79.99, "{ends:?}");
    }
}

#[test]
fn lines_against_a_nurbs_surface() {
    let s = Surface::Bspline(Arc::new(wavy(true)));
    let mut rng = crate::curve::tests::Lcg(77);
    for _ in 0..24 {
        let o = DVec3::new(
            rng.range(0.0, 20.0),
            rng.range(0.0, 20.0),
            rng.range(-10.0, 10.0),
        );
        let dir = rng.vec(1.0).normalize();
        let c = Curve::Line(Line { origin: o, dir });
        let r = curve_surface_in(&c, -40.0, 40.0, &s).unwrap();
        for h in &r.hits {
            assert!(s.distance(h.point) <= 10.0 * tol::LINEAR, "{h:?}");
            assert!(c.eval(h.t).distance(h.point) <= tol::LINEAR);
        }
        // Every sign change of the distance along the line is a hit.
        let n = 1200;
        let f = |t: f64| signed_distance(&s, c.eval(t));
        for k in 0..n {
            let (t0, t1) = (
                -40.0 + 80.0 * k as f64 / n as f64,
                -40.0 + 80.0 * (k + 1) as f64 / n as f64,
            );
            let (f0, f1) = (f(t0), f(t1));
            if f0 * f1 >= 0.0 || f0.abs().min(f1.abs()) <= 1e-4 {
                continue;
            }
            // Only crossings over the patch (not past its edge) count.
            let (q0, q1) = (s.project(c.eval(t0)), s.project(c.eval(t1)));
            let inside =
                |q: DVec2| q.x > 1e-3 && q.x < 1.0 - 1e-3 && q.y > 1e-3 && q.y < 1.0 - 1e-3;
            if inside(q0) && inside(q1) {
                assert!(
                    r.hits.iter().any(|h| h.t >= t0 - 1e-6 && h.t <= t1 + 1e-6),
                    "missed a crossing in [{t0}, {t1}]"
                );
            }
        }
    }
}

#[test]
fn bspline_curves_against_analytic_surfaces_and_curves() {
    let w = wavy(false);
    let curve = Curve::Bspline(Arc::new(w.iso(1, 0.37).unwrap()));
    let [lo, hi] = w.domain()[0];
    // Targets placed around the middle of the curve so that it crosses them.
    let m = curve.eval(0.5);
    let targets = [
        Surface::Plane(Plane {
            origin: m,
            x: DVec3::Y,
            y: DVec3::Z,
        }),
        Surface::Cylinder(Cylinder {
            frame: at(m.x + 2.0, m.y, m.z),
            radius: 4.0,
        }),
        Surface::Sphere(Sphere {
            frame: at(m.x - 1.0, m.y + 1.0, m.z),
            radius: 6.0,
        }),
        Surface::Torus(Torus {
            frame: Frame::new(m + DVec3::new(5.0, 0.0, 0.0), DVec3::Y, DVec3::Z).unwrap(),
            major: 5.0,
            minor: 2.0,
        }),
        Surface::Cone(Cone {
            frame: at(m.x, m.y, m.z - 6.0),
            radius: 0.5,
            half_angle: 0.6,
        }),
        Surface::Bspline(Arc::new({
            let w = wall();
            let shift = m - w.eval(DVec2::splat(0.5));
            w.map(|p| p + shift, false)
        })),
    ];
    for s in targets {
        let r = curve_surface_in(&curve, lo, hi, &s).unwrap();
        assert!(!r.hits.is_empty(), "{:?}", s.domain());
        for h in &r.hits {
            assert!(s.distance(h.point) <= 10.0 * tol::LINEAR);
            assert!(curve.eval(h.t).distance(h.point) <= tol::LINEAR);
        }
    }
    // A line through a known point of the curve, and the curve against a
    // reversed copy of itself (the same carrier).
    let t = 0.61;
    let p = curve.eval(t);
    let line = Curve::Line(Line {
        origin: p - DVec3::new(0.2, 1.0, 0.3).normalize() * 5.0,
        dir: DVec3::new(0.2, 1.0, 0.3).normalize(),
    });
    let r = curve_curve_in(&curve, [lo, hi], &line, [0.0, 10.0]).unwrap();
    assert!(r.hits.iter().any(|h| (h.ta - t).abs() < 1e-6), "{r:?}");
    let back = match &curve {
        Curve::Bspline(b) => Curve::Bspline(Arc::new(b.reversed())),
        _ => unreachable!(),
    };
    let r = curve_curve_in(&curve, [lo, hi], &back, [lo, hi]).unwrap();
    assert_eq!(r.overlaps.len(), 1);
    assert!(r.overlaps[0].sign < 0.0);
}

#[test]
fn fitted_intersections_with_a_nurbs_surface() {
    let a = Surface::Bspline(dome());
    let b = Surface::Sphere(Sphere {
        frame: at(10.0, 8.0, 8.0),
        radius: 4.0,
    });
    let fits = crate::bspline::intersect_surfaces(&a, &b, &region(), 1e-4).unwrap();
    assert!(!fits.is_empty());
    for f in &fits {
        assert!(f.deviation <= 1e-4);
        for k in 0..=50 {
            let s = k as f64 / 50.0;
            let c = f.curve.eval(s);
            assert!(a.eval(f.pcurve_a.eval(s)).distance(c) <= 1e-4);
            assert!(b.eval(f.pcurve_b.eval(s)).distance(c) <= 1e-4);
        }
    }
}
