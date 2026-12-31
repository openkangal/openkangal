// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the B-spline module: analytic comparisons, refinement, fitting,
//! surfaces and traced intersections.

use super::*;
use crate::curve::tests::Lcg;
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::geom::{Frame, Plane};
use crate::intersect::{signed_distance, Aabb};
use crate::surface::tests::random_frame;
use crate::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

// ---------------------------------------------------------------- fixtures

/// A random clamped curve of degree 2..=4 over `[0, 1]`, rational when
/// `rational`.
fn random_curve(rng: &mut Lcg, rational: bool) -> BsplineCurve {
    let p = 2 + (rng.next() * 3.0) as usize;
    let n = p + 3 + (rng.next() * 6.0) as usize;
    let mut inner: Vec<f64> = (0..n - p - 1).map(|_| rng.range(0.05, 0.95)).collect();
    inner.sort_by(f64::total_cmp);
    let mut knots = vec![0.0; p + 1];
    knots.extend(inner);
    knots.extend(vec![1.0; p + 1]);
    let points = (0..n).map(|_| rng.vec(20.0)).collect();
    let weights = rational.then(|| (0..n).map(|_| rng.range(0.5, 2.0)).collect());
    Bspline::new(p, knots, points, weights).unwrap()
}

/// `n` parameters spread over the domain, ends included.
fn params(c: &BsplineCurve, n: usize) -> Vec<f64> {
    let [a, b] = c.domain();
    (0..=n).map(|k| a + (b - a) * k as f64 / n as f64).collect()
}

/// The basis function `N_{i,p}(t)` by the plain Cox–de Boor recursion (the
/// definition, for comparison with the triangle in the module).
fn cox_de_boor(knots: &[f64], i: usize, p: usize, t: f64, last: bool) -> f64 {
    if p == 0 {
        let inside = knots[i] <= t && t < knots[i + 1];
        // The end of the domain belongs to the last non-empty span.
        let at_end = last && t == knots[i + 1] && knots[i] < knots[i + 1];
        return if inside || at_end { 1.0 } else { 0.0 };
    }
    let mut v = 0.0;
    let d0 = knots[i + p] - knots[i];
    if d0 > 0.0 {
        v += (t - knots[i]) / d0 * cox_de_boor(knots, i, p - 1, t, last);
    }
    let d1 = knots[i + p + 1] - knots[i + 1];
    if d1 > 0.0 {
        v += (knots[i + p + 1] - t) / d1 * cox_de_boor(knots, i + 1, p - 1, t, last);
    }
    v
}

fn by_definition(c: &BsplineCurve, t: f64) -> DVec3 {
    let n = c.points().len();
    let last_span = (0..c.knots().len() - 1)
        .rev()
        .find(|&i| c.knots()[i] < c.knots()[i + 1])
        .unwrap();
    let mut a = DVec3::ZERO;
    let mut w = 0.0;
    for i in 0..n {
        let last = i + c.degree() >= last_span && t == c.domain()[1];
        let b = cox_de_boor(c.knots(), i, c.degree(), t, last) * c.weight(i);
        a += c.points()[i] * b;
        w += b;
    }
    a / w
}

fn close(a: DVec3, b: DVec3, tol: f64) -> bool {
    a.distance(b) <= tol * (1.0 + a.length().max(b.length()))
}

// ------------------------------------------------------- curves: evaluation

#[test]
fn evaluation_matches_the_cox_de_boor_definition() {
    let mut rng = Lcg(101);
    for k in 0..40 {
        let c = random_curve(&mut rng, k % 2 == 0);
        for t in params(&c, 37) {
            assert!(close(c.eval(t), by_definition(&c, t), 1e-12), "{t}");
        }
    }
}

#[test]
fn derivatives_match_finite_differences() {
    let mut rng = Lcg(102);
    for k in 0..40 {
        let c = random_curve(&mut rng, k % 2 == 1);
        let breaks = c.breaks();
        for w in breaks.windows(2) {
            // Inside the span, away from the knots (one-sided derivatives).
            let t = w[0] + 0.37 * (w[1] - w[0]);
            let h = 1e-5 * (w[1] - w[0]);
            let [_, d1, d2] = c.ders(t);
            let fd1 = (c.eval(t + h) - c.eval(t - h)) / (2.0 * h);
            let fd2 = (c.d1(t + h) - c.d1(t - h)) / (2.0 * h);
            let s = 1.0 + d1.length() + d2.length();
            assert!((fd1 - d1).length() < 1e-5 * s, "d1 {fd1} {d1}");
            assert!((fd2 - d2).length() < 1e-4 * s, "d2 {fd2} {d2}");
        }
    }
}

#[test]
fn invalid_curve_data_is_refused() {
    let pts = vec![DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z];
    let k = vec![0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0];
    assert!(Bspline::new(2, k.clone(), pts.clone(), None).is_ok());
    assert_eq!(
        Bspline::new(0, k.clone(), pts.clone(), None),
        Err(BsplineError::BadDegree { degree: 0 })
    );
    assert!(matches!(
        Bspline::new(2, k[..6].to_vec(), pts.clone(), None),
        Err(BsplineError::KnotCount { .. })
    ));
    assert!(matches!(
        Bspline::new(
            2,
            vec![0.0, 0.0, 0.0, 0.7, 0.5, 1.0, 1.0],
            pts.clone(),
            None
        ),
        Err(BsplineError::DecreasingKnots { .. })
    ));
    assert_eq!(
        Bspline::new(2, k.clone(), pts.clone(), Some(vec![1.0, 1.0, 0.0, 1.0])),
        Err(BsplineError::BadWeight { index: 2 })
    );
    assert_eq!(
        Bspline::new(
            2,
            vec![0.0, 0.0, 0.2, 0.5, 1.0, 1.0, 1.0],
            pts.clone(),
            None
        ),
        Err(BsplineError::NotClamped)
    );
    let mut bad = pts.clone();
    bad[1] = DVec3::NAN;
    assert_eq!(Bspline::new(2, k, bad, None), Err(BsplineError::NotFinite));
}

// ------------------------------------------------- curves: exact conversion

#[test]
fn nurbs_circle_lies_on_the_circle() {
    let mut rng = Lcg(103);
    for k in 0..30 {
        let (x, y) = rng.axes();
        let circle = Circle {
            center: rng.vec(100.0),
            x,
            y,
            radius: rng.range(0.1, 80.0),
        };
        let t0 = rng.range(-PI, PI);
        let span = if k % 3 == 0 {
            TAU
        } else {
            rng.range(0.01, TAU)
        };
        let (nurbs, map) = BsplineCurve::from_curve(&Curve::Circle(circle), t0, t0 + span).unwrap();
        assert_eq!(nurbs.domain(), [t0, t0 + span]);
        let n = circle.normal();
        for s in params(&nurbs, 200) {
            let p = nurbs.eval(s);
            let d = p - circle.center;
            assert!((d.length() - circle.radius).abs() < 1e-9 * (1.0 + circle.radius));
            assert!(d.dot(n).abs() < 1e-9 * (1.0 + circle.radius));
            // The parameter map gives the analytic point.
            let theta = map.to_analytic(s);
            assert!(close(p, circle.eval(theta), 1e-9), "{s} -> {theta}");
            assert!((map.to_nurbs(theta) - s).abs() < 1e-9 * (1.0 + s.abs()));
        }
        assert!(close(nurbs.start(), circle.eval(t0), 1e-12));
        assert!(close(nurbs.end(), circle.eval(t0 + span), 1e-12));
        if span == TAU {
            assert!(nurbs.is_closed());
        }
    }
}

#[test]
fn nurbs_ellipse_and_line_match_the_analytic_curves() {
    let mut rng = Lcg(104);
    for _ in 0..30 {
        let (x, y) = rng.axes();
        let e = Ellipse {
            center: rng.vec(50.0),
            x,
            y,
            a: rng.range(0.5, 40.0),
            b: rng.range(0.5, 40.0),
        };
        let t0 = rng.range(0.0, TAU);
        let t1 = t0 + rng.range(0.1, TAU);
        let (nurbs, map) = BsplineCurve::from_curve(&Curve::Ellipse(e), t0, t1).unwrap();
        for s in params(&nurbs, 150) {
            let theta = map.to_analytic(s);
            assert!(close(nurbs.eval(s), e.eval(theta), 1e-9));
        }
        let line = Line {
            origin: rng.vec(10.0),
            dir: rng.unit(),
        };
        let (seg, map) = BsplineCurve::from_curve(&Curve::Line(line), -3.0, 7.0).unwrap();
        assert_eq!(map, ParamMap::Same);
        for s in params(&seg, 10) {
            assert!(close(seg.eval(s), line.eval(s), 1e-12));
        }
    }
}

#[test]
fn quadratic_arc_parameter_map_is_monotone_and_hits_the_joints() {
    let map = ArcMap::new(0.3, 5.0);
    assert_eq!(map.pieces, 4);
    let mut last = f64::NEG_INFINITY;
    for k in 0..=1000 {
        let t = 0.3 + 5.0 * k as f64 / 1000.0;
        let a = map.to_angle(t);
        assert!(a > last);
        last = a;
    }
    // Joints: knot values are angles.
    for j in 0..=4 {
        let theta = 0.3 + 5.0 * j as f64 / 4.0;
        assert!((map.to_nurbs(theta) - theta).abs() < 1e-12);
    }
}

// --------------------------------------------------- curves: refinement

#[test]
fn knot_insertion_and_refinement_keep_the_shape() {
    let mut rng = Lcg(105);
    for k in 0..30 {
        let c = random_curve(&mut rng, k % 2 == 0);
        let t = rng.range(0.1, 0.9);
        let once = c.insert_knot(t, 1).unwrap();
        let twice = c.insert_knot(t, 2).unwrap();
        let many: Vec<f64> = (0..12).map(|_| rng.range(0.01, 0.99)).collect();
        let refined = c.refine_knots(&many).unwrap();
        assert_eq!(once.points().len(), c.points().len() + 1);
        assert_eq!(refined.points().len(), c.points().len() + 12);
        for s in params(&c, 101) {
            let p = c.eval(s);
            for d in [&once, &twice, &refined] {
                assert!(close(d.eval(s), p, 1e-12), "{s}");
            }
        }
        // Too many repeats is refused.
        assert!(c.insert_knot(t, c.degree() + 1).is_err());
        assert!(c.insert_knot(1.5, 1).is_err());
    }
}

#[test]
fn split_pieces_continue_the_curve() {
    let mut rng = Lcg(106);
    for k in 0..30 {
        let c = random_curve(&mut rng, k % 2 == 1);
        let t = rng.range(0.05, 0.95);
        let (l, r) = c.split(t).unwrap();
        assert_eq!(l.domain(), [0.0, t]);
        assert_eq!(r.domain(), [t, 1.0]);
        for s in params(&c, 60) {
            let piece = if s <= t { &l } else { &r };
            assert!(close(piece.eval(s), c.eval(s), 1e-11), "{s}");
        }
        assert!(close(l.end(), r.start(), 1e-12));
    }
}

#[test]
fn reversal_runs_the_curve_backwards() {
    let mut rng = Lcg(107);
    for k in 0..20 {
        let c = random_curve(&mut rng, k % 2 == 0);
        let r = c.reversed();
        assert_eq!(r.domain(), c.domain());
        for s in params(&c, 50) {
            assert!(close(r.eval(1.0 - s), c.eval(s), 1e-12));
            let (a, b) = (r.d1(1.0 - s), c.d1(s));
            assert!(close(a, -b, 1e-9));
        }
        assert_eq!(r.reversed().points(), c.points());
    }
}

#[test]
fn degree_elevation_keeps_the_shape() {
    let mut rng = Lcg(108);
    for k in 0..15 {
        let c = random_curve(&mut rng, k % 2 == 0);
        let e = c.elevate(2).unwrap();
        assert_eq!(e.degree(), c.degree() + 2);
        for s in params(&c, 80) {
            assert!(close(e.eval(s), c.eval(s), 1e-9));
        }
    }
}

// ------------------------------------------------------ curves: queries

#[test]
fn inversion_returns_the_parameter_used_to_evaluate() {
    let mut rng = Lcg(109);
    let mut checked = 0;
    for k in 0..30 {
        let c = random_curve(&mut rng, k % 2 == 0);
        for s in params(&c, 40) {
            let p = c.eval(s);
            let (t, q) = c.closest(p);
            assert!(q.distance(p) < 1e-9 * (1.0 + p.length()), "{s}: {t}");
            // Where the curve does not come back near itself, the parameter
            // is the one used.
            if c.closest_all(p, 1e-6).len() == 1 && c.d1(s).length() > 1e-3 {
                assert!(
                    (t - s).abs() < 1e-7,
                    "{s} -> {t}: {:?} d1 {} {} at {} {}",
                    c.closest_all(p, 1e-6),
                    c.d1(s),
                    c.d1(t),
                    c.eval(t),
                    p
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 500);
}

#[test]
fn closest_point_beats_dense_sampling() {
    let mut rng = Lcg(110);
    for k in 0..20 {
        let c = random_curve(&mut rng, k % 2 == 1);
        for _ in 0..5 {
            let q = rng.vec(30.0);
            let (_, p) = c.closest(q);
            let d = p.distance(q);
            for s in params(&c, 2000) {
                assert!(c.eval(s).distance(q) >= d - 1e-9 * (1.0 + d));
            }
        }
    }
}

#[test]
fn bounding_box_contains_the_curve() {
    let mut rng = Lcg(111);
    for k in 0..20 {
        let c = random_curve(&mut rng, k % 2 == 0);
        let (lo, hi) = c.bbox();
        let (hlo, hhi) = c.hull_box();
        assert!(
            lo.cmpge(hlo - DVec3::splat(1e-9)).all() && hi.cmple(hhi + DVec3::splat(1e-9)).all()
        );
        for s in params(&c, 500) {
            let p = c.eval(s);
            assert!(p.cmpge(lo - DVec3::splat(1e-9)).all(), "{p} {lo}");
            assert!(p.cmple(hi + DVec3::splat(1e-9)).all(), "{p} {hi}");
        }
    }
}

#[test]
fn periodic_curve_is_closed_and_smooth_at_the_seam() {
    let pts: Vec<DVec3> = (0..6)
        .map(|k| {
            let a = k as f64 * TAU / 6.0;
            DVec3::new(a.cos() * 10.0, a.sin() * 7.0, (2.0 * a).sin())
        })
        .collect();
    let c = Bspline::periodic(3, &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0], pts, None).unwrap();
    assert!(c.is_periodic() && c.is_closed());
    assert!(close(c.eval(0.0), c.eval(6.0), 1e-12));
    assert!(close(c.d1(1e-9), c.d1(6.0 - 1e-9), 1e-6));
    assert!(close(c.eval(-0.5), c.eval(5.5), 1e-12));
    // Opening and refining a periodic curve keeps the shape.
    let open = c.to_clamped();
    let refined = c.refine_knots(&[0.5, 2.25, 4.75]).unwrap();
    for k in 0..=60 {
        let t = 6.0 * k as f64 / 60.0;
        assert!(close(open.eval(t), c.eval(t), 1e-12));
        assert!(close(refined.eval(t), c.eval(t), 1e-12));
    }
}

// ---------------------------------------------------------- fitting

#[test]
fn interpolation_passes_through_the_points_with_the_end_tangents() {
    let pts: Vec<DVec3> = (0..9)
        .map(|k| {
            let t = k as f64 * 0.7;
            DVec3::new(t * 10.0, (t * 1.3).sin() * 8.0, t * t)
        })
        .collect();
    let d0 = DVec3::new(1.0, 1.0, 0.0);
    let d1 = DVec3::new(1.0, -0.2, 0.5);
    let c = BsplineCurve::interpolate(
        &pts,
        &Interpolation {
            start_tangent: Some(d0),
            end_tangent: Some(d1),
            ..Interpolation::default()
        },
    )
    .unwrap();
    for p in &pts {
        assert!(c.closest(*p).1.distance(*p) < 1e-9);
    }
    assert!(c.start_tangent().normalize().dot(d0.normalize()) > 1.0 - 1e-12);
    assert!(c.end_tangent().normalize().dot(d1.normalize()) > 1.0 - 1e-12);
    // Closed interpolation through the same points.
    let closed = BsplineCurve::interpolate(
        &pts,
        &Interpolation {
            closed: true,
            ..Interpolation::default()
        },
    )
    .unwrap();
    assert!(closed.is_periodic());
    for p in &pts {
        assert!(closed.closest(*p).1.distance(*p) < 1e-9);
    }
}

#[test]
fn interpolation_at_given_parameters_hits_each_point_there() {
    let mut rng = Lcg(112);
    let pts: Vec<DVec2> = (0..300)
        .map(|k| DVec2::new(k as f64, rng.range(-1.0, 1.0)))
        .collect();
    let s: Vec<f64> = (0..300).map(|k| k as f64 / 299.0).collect();
    let c = BsplineCurve2::interpolate_at(&pts, &s, 3, false).unwrap();
    for (p, t) in pts.iter().zip(&s) {
        assert!(c.eval(*t).distance(*p) < 1e-9);
    }
    // A periodic one: 299 points plus the return to the first at 1.
    let ring: Vec<DVec2> = (0..299)
        .map(|k| {
            let a = TAU * k as f64 / 299.0;
            DVec2::new(a.cos(), a.sin()) * (5.0 + (7.0 * a).sin())
        })
        .collect();
    let c = BsplineCurve2::interpolate_at(&ring, &s, 3, true).unwrap();
    for (p, t) in ring.iter().zip(&s) {
        assert!(c.eval(*t).distance(*p) < 1e-9);
    }
    assert!(BsplineCurve2::interpolate_at(&ring, &s[..299], 3, true).is_err());
}

/// The largest distance from dense samples of `f` to the curve (global
/// closest point: an independent check of the reported deviation).
fn true_deviation(c: &BsplineCurve, f: &dyn Fn(f64) -> DVec3, t0: f64, t1: f64) -> f64 {
    (0..=400)
        .map(|k| {
            let q = f(t0 + (t1 - t0) * k as f64 / 400.0);
            c.closest(q).1.distance(q)
        })
        .fold(0.0, f64::max)
}

#[test]
fn approximated_helix_stays_within_the_stated_deviation() {
    let helix = |t: f64| DVec3::new(12.0 * t.cos(), 12.0 * t.sin(), 3.0 * t);
    for tol in [1e-3, 1e-6] {
        let fit = BsplineCurve::approximate(helix, 0.0, 4.0 * PI, false, 3, tol).unwrap();
        assert!(fit.deviation <= tol);
        assert!(fit.curve.start().distance(helix(0.0)) < 1e-12);
        let real = true_deviation(&fit.curve, &helix, 0.0, 4.0 * PI);
        assert!(real <= 1.5 * tol, "tol {tol}: real {real}");
        // A tighter tolerance needs more samples.
        assert!(fit.samples.len() > 8);
    }
}

#[test]
fn approximated_closed_curve_is_periodic_and_within_tolerance() {
    let knot = |t: f64| {
        DVec3::new(
            (t.sin() + 2.0 * (2.0 * t).sin()) * 5.0,
            (t.cos() - 2.0 * (2.0 * t).cos()) * 5.0,
            -(3.0 * t).sin() * 5.0,
        )
    };
    let tol = 1e-5;
    let fit = BsplineCurve::approximate(knot, 0.0, TAU, true, 3, tol).unwrap();
    assert!(fit.curve.is_periodic());
    assert!(fit.deviation <= tol);
    assert!(true_deviation(&fit.curve, &knot, 0.0, TAU) <= 1.5 * tol);
}

#[test]
fn approximation_reports_bad_input() {
    let f = |t: f64| DVec3::new(t, 0.0, 0.0);
    assert!(BsplineCurve::approximate(f, 1.0, 0.0, false, 3, 1e-6).is_err());
    assert!(BsplineCurve::approximate(f, 0.0, 1.0, false, 3, 0.0).is_err());
    // A curve with a corner cannot be met by a smooth fit within a
    // tolerance far below the corner's rounding: the error says how close
    // it came.
    let corner = |t: f64| DVec3::new(t, t.abs(), 0.0);
    match BsplineCurve::approximate(corner, -1.0, 1.0, false, 3, 1e-14) {
        Err(BsplineError::NotWithinTolerance { deviation }) => assert!(deviation > 1e-14),
        Ok(a) => assert!(a.deviation <= 1e-14),
        Err(e) => panic!("{e}"),
    }
}

// --------------------------------------------------------- surfaces

fn analytic_patches(rng: &mut Lcg) -> Vec<(Surface, [f64; 2], [f64; 2])> {
    let mut out = Vec::new();
    for _ in 0..6 {
        let f = random_frame(rng);
        let u0 = rng.range(0.0, TAU);
        let u = [u0, u0 + rng.range(0.3, TAU)];
        let plane = Plane {
            origin: f.origin,
            x: f.x,
            y: f.y,
        };
        out.push((Surface::Plane(plane), [-5.0, 7.0], [-2.0, 9.0]));
        out.push((
            Surface::Cylinder(Cylinder {
                frame: f,
                radius: rng.range(0.5, 30.0),
            }),
            u,
            [-10.0, 15.0],
        ));
        let cone = Cone {
            frame: f,
            radius: rng.range(1.0, 20.0),
            half_angle: rng.range(0.1, 1.2),
        };
        out.push((Surface::Cone(cone), u, [cone.apex_v() + 0.5, 12.0]));
        out.push((
            Surface::Sphere(Sphere {
                frame: f,
                radius: rng.range(0.5, 30.0),
            }),
            u,
            [rng.range(-FRAC_PI_2, -0.2), rng.range(0.2, FRAC_PI_2)],
        ));
        let minor = rng.range(0.5, 10.0);
        let v0 = rng.range(0.0, TAU);
        out.push((
            Surface::Torus(Torus {
                frame: f,
                major: minor + rng.range(0.5, 20.0),
                minor,
            }),
            u,
            [v0, v0 + rng.range(0.5, TAU)],
        ));
    }
    out
}

#[test]
fn nurbs_forms_of_the_analytic_surfaces_lie_on_them() {
    let mut rng = Lcg(113);
    for (s, u, v) in analytic_patches(&mut rng) {
        let patch = BsplineSurface::from_surface(&s, u, v).unwrap();
        let [du, dv] = patch.surface.domain();
        assert_eq!(du, [patch.u.to_nurbs(u[0]), patch.u.to_nurbs(u[1])]);
        for i in 0..=12 {
            for j in 0..=12 {
                let st = DVec2::new(
                    du[0] + (du[1] - du[0]) * i as f64 / 12.0,
                    dv[0] + (dv[1] - dv[0]) * j as f64 / 12.0,
                );
                let p = patch.surface.eval(st);
                let scale = 1.0 + p.length();
                assert!(s.distance(p) < 1e-9 * scale, "{s:?} {st}");
                // The parameter maps give the analytic point and normal.
                let uv = patch.to_analytic(st);
                assert!(close(p, s.eval(uv), 1e-9), "{s:?} {st} -> {uv}");
                assert!((patch.to_nurbs(uv) - st).length() < 1e-9 * (1.0 + st.length()));
                let pole = s.pole_at(p, 1e-6).is_some();
                if !pole {
                    let n = patch.surface.normal(st);
                    assert!(n.dot(s.normal(uv)) > 1.0 - 1e-9, "{s:?} {st}");
                }
            }
        }
    }
}

#[test]
fn nurbs_cylinder_point_lies_on_the_cylinder() {
    let cyl = Cylinder {
        frame: Frame::new(
            DVec3::new(5.0, -3.0, 2.0),
            DVec3::new(1.0, 2.0, 2.0),
            DVec3::X,
        )
        .unwrap(),
        radius: 7.5,
    };
    let patch =
        BsplineSurface::from_surface(&Surface::Cylinder(cyl), [0.0, TAU], [-4.0, 20.0]).unwrap();
    assert_eq!(patch.surface.degree(), [2, 1]);
    let mut rng = Lcg(114);
    let [du, dv] = patch.surface.domain();
    for _ in 0..500 {
        let st = DVec2::new(rng.range(du[0], du[1]), rng.range(dv[0], dv[1]));
        let l = cyl.frame.to_local(patch.surface.eval(st));
        assert!((l.x.hypot(l.y) - 7.5).abs() < 1e-12 * 10.0);
        assert!((l.z - st.y).abs() < 1e-12 * 30.0);
    }
}

#[test]
fn surface_inversion_returns_the_parameters_used_to_evaluate() {
    let mut rng = Lcg(115);
    for (s, u, v) in analytic_patches(&mut rng) {
        let patch = BsplineSurface::from_surface(&s, u, v).unwrap();
        let surf = &patch.surface;
        let [du, dv] = surf.domain();
        for _ in 0..30 {
            // Stay away from the poles, where u is not determined.
            let st = DVec2::new(
                rng.range(du[0], du[1]),
                dv[0] + (dv[1] - dv[0]) * rng.range(0.05, 0.95),
            );
            let p = surf.eval(st);
            let back = surf.project(p);
            assert!(
                surf.eval(back).distance(p) < 1e-9 * (1.0 + p.length()),
                "{s:?}"
            );
            // A full turn: u = start and u = end are the same point.
            let full = du[1] - du[0] >= TAU - 1e-9 && matches!(s, Surface::Cylinder(_));
            if !full {
                assert!(
                    (back - st).length() < 1e-7 * (1.0 + st.length()),
                    "{s:?} {st} {back}"
                );
            }
        }
        // Off the surface: the foot is a closest point.
        let p = surf.eval(DVec2::new(0.5 * (du[0] + du[1]), 0.5 * (dv[0] + dv[1])));
        let q = p + surf.normal(surf.project(p)) * 0.3;
        let foot = surf.eval(surf.project(q));
        assert!(foot.distance(q) <= 0.3 + 1e-9);
    }
}

#[test]
fn surface_partials_match_finite_differences() {
    let mut rng = Lcg(116);
    for (s, u, v) in analytic_patches(&mut rng) {
        let surf = BsplineSurface::from_surface(&s, u, v).unwrap().surface;
        let [du, dv] = surf.domain();
        for _ in 0..10 {
            let st = DVec2::new(
                du[0] + (du[1] - du[0]) * rng.range(0.1, 0.9),
                dv[0] + (dv[1] - dv[0]) * rng.range(0.1, 0.9),
            );
            let [su, sv] = surf.d1(st);
            let h = 1e-6;
            let fu = (surf.eval(st + DVec2::X * h) - surf.eval(st - DVec2::X * h)) / (2.0 * h);
            let fv = (surf.eval(st + DVec2::Y * h) - surf.eval(st - DVec2::Y * h)) / (2.0 * h);
            // Knots inside: the one-sided derivative may differ; skip those.
            let at_knot =
                |dir: usize, t: f64| surf.knots(dir).iter().any(|&k| (k - t).abs() < 2.0 * h);
            if !at_knot(0, st.x) {
                assert!((fu - su).length() < 1e-5 * (1.0 + su.length()), "{s:?}");
            }
            if !at_knot(1, st.y) {
                assert!((fv - sv).length() < 1e-5 * (1.0 + sv.length()), "{s:?}");
            }
        }
    }
}

#[test]
fn surface_box_contains_the_surface() {
    let mut rng = Lcg(117);
    for (s, u, v) in analytic_patches(&mut rng) {
        let surf = BsplineSurface::from_surface(&s, u, v).unwrap().surface;
        let (lo, hi) = surf.bbox();
        let [du, dv] = surf.domain();
        for i in 0..=20 {
            for j in 0..=20 {
                let p = surf.eval(DVec2::new(
                    du[0] + (du[1] - du[0]) * i as f64 / 20.0,
                    dv[0] + (dv[1] - dv[0]) * j as f64 / 20.0,
                ));
                assert!(
                    p.cmpge(lo - DVec3::splat(1e-9)).all()
                        && p.cmple(hi + DVec3::splat(1e-9)).all()
                );
            }
        }
    }
}

#[test]
fn invalid_surface_data_and_rectangles_are_refused() {
    let k = vec![0.0, 0.0, 1.0, 1.0];
    let pts = vec![DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::ONE];
    assert!(BsplineSurface::new([1, 1], [k.clone(), k.clone()], [2, 2], pts.clone(), None).is_ok());
    assert!(matches!(
        BsplineSurface::new(
            [1, 1],
            [k.clone(), k.clone()],
            [2, 2],
            pts[..3].to_vec(),
            None
        ),
        Err(SurfaceError::PointCount { .. })
    ));
    assert!(matches!(
        BsplineSurface::new(
            [1, 1],
            [k.clone(), vec![0.0, 1.0, 1.0]],
            [2, 2],
            pts.clone(),
            None
        ),
        Err(SurfaceError::Knots { dir: 1, .. })
    ));
    assert_eq!(
        BsplineSurface::new(
            [1, 1],
            [k.clone(), k],
            [2, 2],
            pts,
            Some(vec![1.0, -1.0, 1.0, 1.0])
        ),
        Err(SurfaceError::BadWeight { index: 1 })
    );
    let cyl = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 2.0,
    });
    assert_eq!(
        BsplineSurface::from_surface(&cyl, [0.0, 7.0], [0.0, 1.0]),
        Err(SurfaceError::BadDomain)
    );
    assert_eq!(
        BsplineSurface::from_surface(&cyl, [0.0, 1.0], [0.0, f64::INFINITY]),
        Err(SurfaceError::BadDomain)
    );
    let sphere = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: 2.0,
    });
    assert_eq!(
        BsplineSurface::from_surface(&sphere, [0.0, 1.0], [0.0, 2.0]),
        Err(SurfaceError::BadDomain)
    );
}

// ------------------------------------------------------- intersections

fn world_box(h: f64) -> Aabb {
    Aabb::around(DVec3::ZERO, h)
}

/// Checks a fitted intersection: on both surfaces within `tol` at dense
/// samples, pcurves mapping onto the curve, the reported deviation within
/// `tol`.
fn check_fit(a: &Surface, b: &Surface, f: &FittedIntersection, tol: f64) {
    assert!(f.deviation <= tol, "deviation {}", f.deviation);
    for k in 0..=1000 {
        let s = k as f64 / 1000.0;
        let p = f.curve.eval(s);
        assert!(signed_distance(a, p).abs() <= 2.0 * tol, "{s}: off a");
        assert!(signed_distance(b, p).abs() <= 2.0 * tol, "{s}: off b");
        assert!(
            a.eval(f.pcurve_a.eval(s)).distance(p) <= 2.0 * tol,
            "{s}: pcurve a"
        );
        assert!(
            b.eval(f.pcurve_b.eval(s)).distance(p) <= 2.0 * tol,
            "{s}: pcurve b"
        );
    }
}

#[test]
fn plane_cylinder_ellipse_matches_the_analytic_ellipse() {
    // A cylinder of radius 10 along z, cut by a plane through the origin
    // tilted 30° about x: the ellipse has semi-axes 10 (along x) and
    // 10 / cos 30° (along the tilted y).
    let tilt = 30f64.to_radians();
    let cyl = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 10.0,
    });
    let y = DVec3::new(0.0, tilt.cos(), tilt.sin());
    let plane = Surface::Plane(Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y,
    });
    let ellipse = Ellipse {
        center: DVec3::ZERO,
        x: DVec3::X,
        y,
        a: 10.0,
        b: 10.0 / tilt.cos(),
    };
    for tol in [1e-4, tol::LINEAR] {
        let fits = intersect_surfaces(&plane, &cyl, &world_box(100.0), tol).unwrap();
        assert_eq!(fits.len(), 1);
        let f = &fits[0];
        assert!(f.closed && f.curve.is_periodic());
        check_fit(&plane, &cyl, f, tol);
        let curve = Curve::Ellipse(ellipse);
        for k in 0..=2000 {
            let p = f.curve.eval(k as f64 / 2000.0);
            assert!(curve.distance(p) <= tol, "{p}: {}", curve.distance(p));
        }
        // And the whole ellipse is covered: every point of it is near the fit.
        for k in 0..200 {
            let q = ellipse.eval(TAU * k as f64 / 200.0);
            assert!(f.curve.closest(q).1.distance(q) <= 2.0 * tol);
        }
        // The pcurve on the cylinder runs once around (u over 2π), the one
        // on the plane closes.
        let pa = &f.pcurve_a;
        assert!(pa.is_periodic());
        let pb = &f.pcurve_b;
        assert!(!pb.is_periodic());
        assert!(((pb.end() - pb.start()).x.abs() - TAU).abs() < 1e-9);
    }
}

#[test]
fn crossing_cylinders_of_different_radii_give_two_fitted_loops() {
    // A thin cylinder (r = 6) through a thick one (R = 20) at 60° between
    // the axes: two closed loops where it enters and leaves.
    let big = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 20.0,
    });
    let axis = DVec3::new(60f64.to_radians().sin(), 0.0, 60f64.to_radians().cos());
    let small = Surface::Cylinder(Cylinder {
        frame: Frame::new(DVec3::new(0.0, 3.0, 0.0), axis, DVec3::Y).unwrap(),
        radius: 6.0,
    });
    let tol = 1e-5;
    let fits = intersect_surfaces(&big, &small, &world_box(200.0), tol).unwrap();
    assert_eq!(fits.len(), 2);
    for f in &fits {
        assert!(f.closed);
        check_fit(&big, &small, f, tol);
        // On the thin cylinder the loop runs once around it; on the thick
        // one it closes in the parameter plane.
        assert!(f.pcurve_a.is_periodic());
        assert!(!f.pcurve_b.is_periodic());
    }
    // The two loops are on opposite sides of the big cylinder's axis.
    let ca = fits[0].curve.eval(0.3);
    let cb = fits[1].curve.eval(0.3);
    assert!(ca.dot(axis) * cb.dot(axis) < 0.0);
}

#[test]
fn marching_clips_to_the_region_and_refuses_bad_seeds() {
    let cyl = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 5.0,
    });
    let plane = Surface::Plane(Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::new(0.0, 1.0, 1.0).normalize(),
    });
    // A box cutting the ellipse: an open piece ending on the box.
    let region = Aabb::new(DVec3::new(-10.0, -10.0, -2.0), DVec3::new(10.0, 10.0, 2.0));
    let seed = DVec3::new(5.0, 0.0, 0.0);
    let m = march(&plane, &cyl, seed, &region, 1e-6).unwrap();
    assert!(!m.closed);
    let (first, last) = (m.points[0], *m.points.last().unwrap());
    assert!((first.z.abs() - 2.0).abs() < 1e-6 && (last.z.abs() - 2.0).abs() < 1e-6);
    let f = fit_intersection(&plane, &cyl, &m, 1e-6).unwrap();
    assert!(!f.closed);
    check_fit(&plane, &cyl, &f, 1e-6);
    // Seeds that are not near the curve, outside the region, bad tolerances.
    assert!(matches!(
        march(
            &plane,
            &cyl,
            DVec3::new(5.0, 0.0, 0.0),
            &Aabb::around(DVec3::splat(50.0), 1.0),
            1e-6
        ),
        Err(TraceError::SeedNotOnCurve(_))
    ));
    assert_eq!(
        march(&plane, &cyl, seed, &region, 1e-9),
        Err(TraceError::BadTolerance)
    );
    // Coincident surfaces.
    assert_eq!(
        intersect_surfaces(&cyl, &cyl, &region, 1e-6),
        Err(TraceError::Coincident)
    );
}

// --------------------------------------------------- planar intersections

#[test]
fn planar_curve_meets_line_circle_and_another_curve() {
    // A circle as NURBS against a line through its centre: two crossings.
    let (circle, _) = (
        BsplineCurve2::circle_arc(DVec2::ZERO, DVec2::X, DVec2::Y, 5.0, 0.0, TAU).unwrap(),
        (),
    );
    let hits = circle.intersect_line(DVec2::new(-10.0, 1.0), DVec2::X);
    assert_eq!(hits.len(), 2);
    for h in &hits {
        let Hit2::Point { p, contact, .. } = h else {
            panic!("overlap")
        };
        assert!((p.length() - 5.0).abs() < 1e-9 && (p.y - 1.0).abs() < 1e-9);
        assert_eq!(*contact, Contact::Cross);
    }
    // A tangent line touches once.
    let touch = circle.intersect_line(DVec2::new(0.0, 5.0), DVec2::X);
    assert_eq!(touch.len(), 1);
    assert!(matches!(
        touch[0],
        Hit2::Point {
            contact: Contact::Touch,
            ..
        }
    ));
    // Against a circle: two points.
    let hits = circle.intersect_circle(DVec2::new(6.0, 0.0), 3.0);
    assert_eq!(hits.len(), 2);
    for h in &hits {
        let Hit2::Point { p, .. } = h else { panic!() };
        assert!((p.length() - 5.0).abs() < 1e-9);
        assert!((p.distance(DVec2::new(6.0, 0.0)) - 3.0).abs() < 1e-9);
    }
    // Against an interpolated wave: the crossings lie on both.
    let wave: Vec<DVec2> = (0..=20)
        .map(|k| DVec2::new(-8.0 + k as f64 * 0.8, (k as f64 * 0.9).sin() * 2.0))
        .collect();
    let wave = BsplineCurve2::interpolate(&wave, &Interpolation::default()).unwrap();
    let hits = circle.intersect(&wave);
    assert!(hits.len() >= 2);
    for h in &hits {
        let Hit2::Point { a, b, .. } = *h else {
            panic!()
        };
        assert!(circle.eval(a).distance(wave.eval(b)) <= tol::LINEAR);
    }
    // A figure eight crosses itself once.
    let eight: Vec<DVec2> = (0..16)
        .map(|k| {
            let t = TAU * k as f64 / 16.0;
            DVec2::new(t.sin() * 6.0, (2.0 * t).sin() * 3.0)
        })
        .collect();
    let eight = BsplineCurve2::interpolate(
        &eight,
        &Interpolation {
            closed: true,
            ..Interpolation::default()
        },
    )
    .unwrap();
    let selfs = eight.self_intersections();
    assert_eq!(selfs.len(), 1);
    assert!(!eight.is_simple());
    assert!(circle.is_simple());
}

// ------------------------------------------------------------- fuzz

#[test]
#[ignore = "long fuzz run; run by hand"]
fn long_fuzz_refinement_and_inversion() {
    let mut rng = Lcg(999);
    for k in 0..5000 {
        let c = random_curve(&mut rng, k % 2 == 0);
        let many: Vec<f64> = (0..20).map(|_| rng.range(0.001, 0.999)).collect();
        let r = c.refine_knots(&many).unwrap();
        let (l, rr) = c.split(rng.range(0.01, 0.99)).unwrap();
        for s in params(&c, 50) {
            assert!(close(r.eval(s), c.eval(s), 1e-11));
            let piece = if s <= l.domain()[1] { &l } else { &rr };
            assert!(close(piece.eval(s), c.eval(s), 1e-10));
            let p = c.eval(s);
            let (t, q) = c.closest(p);
            assert!(
                q.distance(p) < 1e-8 * (1.0 + p.length()),
                "{k}: {s} -> {t} at {}; d1 {}; minima {:?}; {c:?}",
                q.distance(p),
                c.d1(s),
                c.local_minima(p)
            );
        }
    }
}

#[test]
#[ignore = "long fuzz run; run by hand"]
fn long_fuzz_random_cylinder_crossings() {
    let mut rng = Lcg(998);
    let mut fitted = 0;
    for _ in 0..200 {
        let big = Surface::Cylinder(Cylinder {
            frame: random_frame(&mut rng),
            radius: rng.range(10.0, 30.0),
        });
        let Surface::Cylinder(bc) = big else {
            unreachable!()
        };
        let axis = (bc.frame.z + rng.unit() * rng.range(0.3, 1.5)).normalize();
        let small = Surface::Cylinder(Cylinder {
            frame: Frame::new(bc.frame.origin + rng.vec(2.0), axis, rng.unit()).unwrap_or(bc.frame),
            radius: rng.range(1.0, 8.0),
        });
        let tol = 1e-5;
        match intersect_surfaces(&big, &small, &Aabb::around(bc.frame.origin, 300.0), tol) {
            Ok(fits) => {
                assert!(!fits.is_empty());
                for f in &fits {
                    check_fit(&big, &small, f, tol);
                }
                fitted += 1;
            }
            // Near-tangent crossings are refused, not fitted wrongly.
            Err(e) => eprintln!("refused: {e}"),
        }
    }
    assert!(fitted >= 180, "{fitted} of 200 fitted");
}

#[test]
fn a_whole_ellipse_is_periodic_and_on_the_ellipse_without_a_seam() {
    let (c, ax, ay) = (
        DVec2::new(3.0, -2.0),
        DVec2::new(8.0, 6.0) * 0.5,
        DVec2::new(-6.0, 8.0) * 0.2,
    );
    let t0 = 0.7;
    let e = Bspline::ellipse_closed(c, ax, ay, t0).unwrap();
    let open = Bspline::ellipse_arc(c, ax, ay, t0, t0 + TAU).unwrap();
    assert!(e.is_periodic() && e.is_closed());
    assert!((e.period().unwrap() - TAU).abs() < 1e-12);
    let [lo, hi] = e.domain();
    assert!((lo - t0).abs() < 1e-12 && (hi - t0 - TAU).abs() < 1e-12);
    for k in 0..=72 {
        let t = t0 + TAU * k as f64 / 72.0;
        // Same parameter as the clamped full turn, and on the ellipse.
        assert!((e.eval(t) - open.eval(t)).length() < 1e-9, "{t}");
        let q = e.eval(t) - c;
        let (x, y) = (
            q.dot(ax) / ax.length_squared(),
            q.dot(ay) / ay.length_squared(),
        );
        assert!((x * x + y * y - 1.0).abs() < 1e-9, "{t}");
    }
    // Smooth across the seam.
    let (d0, d1) = (e.d1(t0 + 1e-9), e.d1(t0 + TAU - 1e-9));
    assert!((d0 - d1).length() < 1e-5 * d0.length());
}

#[test]
fn an_ellipse_written_as_a_spline_knows_its_centre() {
    let c = DVec2::new(3.0, -2.0);
    let (ax, ay) = (DVec2::new(4.0, 3.0), DVec2::new(-1.2, 1.6));
    let whole = Bspline::ellipse_closed(c, ax, ay, 0.7).unwrap();
    let arc = Bspline::ellipse_arc(c, ax, ay, 0.3, 4.0).unwrap();
    let short = Bspline::ellipse_arc(c, ax, ay, 1.0, 1.4).unwrap();
    for e in [&whole, &arc, &short] {
        let found = e.ellipse_center().expect("an ellipse");
        assert!((found - c).length() < 1e-9, "{found}");
    }
    // One point moved: no ellipse any more. A plain parabola is none either.
    let mut points = arc.points().to_vec();
    points[1] += DVec2::new(0.1, 0.0);
    let weights = arc.weights().map(<[f64]>::to_vec);
    let bent = Bspline::new(2, arc.knots().to_vec(), points, weights).unwrap();
    assert_eq!(bent.ellipse_center(), None);
    let parabola = Bspline::bezier(vec![DVec2::ZERO, ax, ay], None).unwrap();
    assert_eq!(parabola.ellipse_center(), None);
}
