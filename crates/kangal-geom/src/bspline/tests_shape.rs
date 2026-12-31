// SPDX-License-Identifier: AGPL-3.0-or-later
//! Freeform shape tool tests (docs/design/freeform-core.md §5): knot
//! removal, degree reduction, rebuild, curve and surface matching, the
//! continuity query and the curvature comb.

use super::shape::basis_ders_n;
use super::*;
use glam::{DVec2, DVec3};

/// A clamped uniform knot vector of `n` points of degree `p` over `[a, b]`.
fn knots(p: usize, n: usize, a: f64, b: f64) -> Vec<f64> {
    let spans = n - p;
    let mut k = vec![a; p + 1];
    for i in 1..spans {
        k.push(a + (b - a) * i as f64 / spans as f64);
    }
    k.extend(std::iter::repeat_n(b, p + 1));
    k
}

fn curve(p: usize, pts: Vec<DVec3>) -> BsplineCurve {
    let n = pts.len();
    BsplineCurve::new(p, knots(p, n, 0.0, 1.0), pts, None).unwrap()
}

/// A wavy cubic space curve of 9 control points over `[0, 1]`.
fn wavy() -> BsplineCurve {
    curve(
        3,
        (0..9)
            .map(|i| {
                let x = i as f64;
                DVec3::new(x, (x * 1.3).sin() * 2.0, (x * 0.7).cos())
            })
            .collect(),
    )
}

/// A surface over `[0, 1]²` of degrees `p × q` and `nu × nv` points.
fn net(
    p: usize,
    q: usize,
    nu: usize,
    nv: usize,
    f: impl Fn(usize, usize) -> DVec3,
) -> BsplineSurface {
    let mut pts = Vec::new();
    for i in 0..nu {
        for j in 0..nv {
            pts.push(f(i, j));
        }
    }
    BsplineSurface::new(
        [p, q],
        [knots(p, nu, 0.0, 1.0), knots(q, nv, 0.0, 1.0)],
        [nu, nv],
        pts,
        None,
    )
    .unwrap()
}

fn bumpy() -> BsplineSurface {
    net(3, 3, 6, 5, |i, j| {
        let (x, y) = (i as f64, j as f64);
        DVec3::new(x, y, (x * 0.9).sin() + (y * 1.1).cos() * 0.5)
    })
}

fn samples(n: usize) -> Vec<f64> {
    (0..=n).map(|k| k as f64 / n as f64).collect()
}

/// `|a − b| <= rel · max(|a|, |b|, 1)`.
fn close(a: DVec3, b: DVec3, rel: f64) -> bool {
    a.distance(b) <= rel * a.length().max(b.length()).max(1.0)
}

// --- derivatives -----------------------------------------------------------

#[test]
fn basis_derivatives_agree_with_the_curve_evaluator() {
    let c = wavy();
    // Off the knots (sixths): the third derivative of a cubic jumps there.
    for &t in &[0.0, 0.13, 0.41, 0.77, 1.0] {
        let d = curve_derivatives(&c, t, 3);
        let [p, d1, d2] = c.ders(t);
        assert!(close(d[0], p, 1e-12) && close(d[1], d1, 1e-12) && close(d[2], d2, 1e-12));
        // Third derivative against a central difference of the second.
        if t > 0.01 && t < 0.99 {
            let h = 1e-5;
            let fd = (c.d2(t + h) - c.d2(t - h)) / (2.0 * h);
            assert!(close(d[3], fd, 1e-5), "{:?} {:?}", d[3], fd);
        }
    }
    // A partition of unity whose derivatives sum to zero.
    let k = knots(4, 9, 0.0, 1.0);
    let b = basis_ders_n(&k, 4, 6, 0.6, 4);
    assert!((b[0].iter().sum::<f64>() - 1.0).abs() < 1e-14);
    for row in &b[1..] {
        assert!(row.iter().sum::<f64>().abs() < 1e-9);
    }
}

#[test]
fn rational_derivatives_agree_with_the_curve_evaluator() {
    let w = wavy();
    let weights: Vec<f64> = (0..9).map(|i| 1.0 + 0.3 * (i as f64).sin().abs()).collect();
    let c = BsplineCurve::new(3, w.knots().to_vec(), w.points().to_vec(), Some(weights)).unwrap();
    for &t in &[0.0, 0.31, 0.62, 1.0] {
        let d = curve_derivatives(&c, t, 2);
        let [p, d1, d2] = c.ders(t);
        assert!(close(d[0], p, 1e-12) && close(d[1], d1, 1e-11) && close(d[2], d2, 1e-10));
    }
}

// --- knot removal ----------------------------------------------------------

#[test]
fn inserted_knots_are_removed_exactly() {
    let c = wavy();
    let r = c.refine_knots(&[0.1, 0.35, 0.35, 0.9]).unwrap();
    let out = remove_knots(&r, 1e-9).unwrap();
    assert!(out.removed >= 4, "{}", out.removed);
    assert!(out.deviation <= 1e-9);
    assert!(out.result.points().len() <= c.points().len());
    for t in samples(400) {
        assert!(out.result.eval(t).distance(c.eval(t)) <= 1e-9);
    }
}

#[test]
fn knot_removal_stays_within_its_bound() {
    let c = wavy().refine_knots(&[0.05, 0.2, 0.45, 0.6, 0.85]).unwrap();
    for bound in [1e-3, 1e-2, 0.1] {
        let out = remove_knots(&c, bound).unwrap();
        assert!(out.deviation <= bound);
        let worst = samples(2000)
            .into_iter()
            .map(|t| out.result.eval(t).distance(c.eval(t)))
            .fold(0.0, f64::max);
        // Measured on dense samples: between them the bound holds up to the
        // sampling.
        assert!(worst <= bound * 1.05, "{worst} > {bound}");
    }
    let looser = remove_knots(&c, 0.1).unwrap();
    let tighter = remove_knots(&c, 1e-3).unwrap();
    assert!(looser.removed >= tighter.removed);
}

#[test]
fn knot_removal_at_zero_bound_removes_nothing() {
    let c = wavy().refine_knots(&[0.3]).unwrap();
    let out = remove_knots(&c, 0.0).unwrap();
    assert_eq!(out.removed, 0);
    assert_eq!(out.result.points(), c.points());
    let s = bumpy().insert_knot(0, 0.4, 1).unwrap();
    let out = remove_surface_knots(&s, 0, 0.0).unwrap();
    assert_eq!(out.removed, 0);
}

#[test]
fn knot_removal_works_on_rational_curves() {
    let w = wavy();
    let weights: Vec<f64> = (0..9).map(|i| 1.0 + 0.25 * (i % 3) as f64).collect();
    let c = BsplineCurve::new(3, w.knots().to_vec(), w.points().to_vec(), Some(weights)).unwrap();
    let r = c.refine_knots(&[0.42, 0.7]).unwrap();
    let out = remove_knots(&r, 1e-9).unwrap();
    assert!(out.removed >= 2);
    assert!(out.result.is_rational());
    for t in samples(300) {
        assert!(out.result.eval(t).distance(c.eval(t)) <= 1e-9);
    }
}

#[test]
fn surface_knots_are_removed_per_direction() {
    let s = bumpy();
    let r = s
        .insert_knot(1, 0.3, 1)
        .unwrap()
        .insert_knot(1, 0.8, 2)
        .unwrap();
    let out = remove_surface_knots(&r, 1, 1e-9).unwrap();
    assert!(out.removed >= 3, "{}", out.removed);
    assert_eq!(out.result.count(), s.count());
    for u in samples(20) {
        for v in samples(20) {
            let uv = DVec2::new(u, v);
            assert!(out.result.eval(uv).distance(s.eval(uv)) <= 1e-9);
        }
    }
    // The other direction has nothing removable within the bound.
    let other = remove_surface_knots(&r, 0, 1e-9).unwrap();
    assert_eq!(other.removed, 0);
}

#[test]
fn knot_removal_refuses_bad_bounds() {
    let c = wavy();
    assert_eq!(
        remove_knots(&c, f64::NAN).unwrap_err(),
        ShapeError::NotFinite
    );
    assert_eq!(
        remove_knots(&c, -1.0).unwrap_err(),
        ShapeError::BadTolerance
    );
    assert_eq!(
        remove_surface_knots(&bumpy(), 0, f64::INFINITY).unwrap_err(),
        ShapeError::NotFinite
    );
    assert!(remove_surface_knots(&bumpy(), 2, 1e-3).is_err());
}

// --- degree reduction --------------------------------------------------------

#[test]
fn an_elevated_curve_is_reduced_exactly() {
    let c = wavy();
    let up = c.elevate(2).unwrap();
    let out = reduce_degree(&up, 2, 1e-9).unwrap();
    assert_eq!(out.result.degree(), 3);
    assert!(out.deviation <= 1e-9);
    for t in samples(300) {
        assert!(out.result.eval(t).distance(c.eval(t)) <= 1e-9);
    }
}

#[test]
fn degree_reduction_refuses_an_unmet_bound() {
    let c = wavy();
    match reduce_degree(&c, 2, 1e-6) {
        Err(ShapeError::NotWithinTolerance { deviation }) => assert!(deviation > 1e-6),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        reduce_degree(&c, 3, 1.0).unwrap_err(),
        ShapeError::BadDegree { degree: 0 }
    );
    assert_eq!(
        reduce_degree(&c, 1, f64::NAN).unwrap_err(),
        ShapeError::NotFinite
    );
    // A loose bound is met.
    let out = reduce_degree(&c, 1, 10.0).unwrap();
    assert_eq!(out.result.degree(), 2);
    assert!(out.deviation <= 10.0);
}

#[test]
fn an_elevated_surface_direction_is_reduced_exactly() {
    // Quadratic in u, written as cubic: elevate every u-line once.
    let s = net(2, 3, 4, 5, |i, j| {
        DVec3::new(i as f64, j as f64, ((i * j) as f64 * 0.4).sin())
    });
    let p = s.points();
    let lines: Vec<BsplineCurve> = (0..5)
        .map(|j| {
            BsplineCurve::new(
                2,
                s.knots(0).to_vec(),
                (0..4).map(|i| p[i * 5 + j]).collect(),
                None,
            )
            .unwrap()
            .elevate(1)
            .unwrap()
        })
        .collect();
    let nu = lines[0].points().len();
    let mut pts = vec![DVec3::ZERO; nu * 5];
    for (j, l) in lines.iter().enumerate() {
        for (i, &q) in l.points().iter().enumerate() {
            pts[i * 5 + j] = q;
        }
    }
    let up = BsplineSurface::new(
        [3, 3],
        [lines[0].knots().to_vec(), s.knots(1).to_vec()],
        [nu, 5],
        pts,
        None,
    )
    .unwrap();
    let out = reduce_surface_degree(&up, 0, 1, 1e-9).unwrap();
    assert_eq!(out.result.degree(), [2, 3]);
    for u in samples(15) {
        for v in samples(15) {
            let uv = DVec2::new(u, v);
            assert!(out.result.eval(uv).distance(s.eval(uv)) <= 1e-9);
        }
    }
    assert!(matches!(
        reduce_surface_degree(&bumpy(), 0, 2, 1e-6),
        Err(ShapeError::NotWithinTolerance { .. })
    ));
}

// --- rebuild -----------------------------------------------------------------

#[test]
fn a_curve_in_the_target_space_rebuilds_exactly() {
    let c = wavy();
    let out = rebuild_curve(&c, 9, 3, [EndPin::Position; 2]).unwrap();
    assert!(out.deviation <= 1e-9, "{}", out.deviation);
}

#[test]
fn rebuild_holds_its_end_pins() {
    let c = wavy();
    for pins in [
        [EndPin::Position, EndPin::Tangent],
        [EndPin::Tangent, EndPin::Curvature],
        [EndPin::Curvature, EndPin::Curvature],
    ] {
        let out = rebuild_curve(&c, 7, 3, pins).unwrap();
        let r = &out.result;
        for (e, pin) in pins.iter().enumerate() {
            let t = if e == 0 { 0.0 } else { 1.0 };
            let a = curve_derivatives(&c, t, 2);
            let b = curve_derivatives(r, t, 2);
            let k = match pin {
                EndPin::Free => 0,
                EndPin::Position => 1,
                EndPin::Tangent => 2,
                EndPin::Curvature => 3,
            };
            for d in 0..k {
                assert!(close(a[d], b[d], 1e-9), "{pins:?} end {e} derivative {d}");
            }
        }
    }
}

#[test]
fn rebuild_reports_the_deviation_it_reached() {
    let c = wavy();
    let coarse = rebuild_curve(&c, 4, 3, [EndPin::Position; 2]).unwrap();
    let fine = rebuild_curve(&c, 20, 3, [EndPin::Tangent; 2]).unwrap();
    assert!(coarse.deviation > 0.1, "{}", coarse.deviation);
    assert!(fine.deviation < coarse.deviation);
    assert!(fine.deviation < 0.05, "{}", fine.deviation);
    // The reported deviation is honest: no input sample is farther.
    for out in [&coarse, &fine] {
        for t in samples(500) {
            let x = c.eval(t);
            let (_, y) = out.result.closest(x);
            assert!(x.distance(y) <= out.deviation * 1.02 + 1e-9);
        }
    }
}

#[test]
fn rebuild_refuses_bad_counts_and_degrees() {
    let c = wavy();
    assert!(matches!(
        rebuild_curve(&c, 3, 3, [EndPin::Free; 2]),
        Err(ShapeError::BadCount { min: 4, .. })
    ));
    assert!(matches!(
        rebuild_curve(&c, 5, 3, [EndPin::Curvature; 2]),
        Err(ShapeError::BadCount { min: 6, .. })
    ));
    assert_eq!(
        rebuild_curve(&c, 5, 0, [EndPin::Free; 2]).unwrap_err(),
        ShapeError::BadDegree { degree: 0 }
    );
    assert_eq!(
        rebuild_curve(&c, 8, 1, [EndPin::Curvature, EndPin::Free]).unwrap_err(),
        ShapeError::BadDegree { degree: 1 }
    );
    assert!(rebuild_surface(&bumpy(), [3, 6], [3, 3], false).is_err());
}

#[test]
fn a_surface_in_the_target_space_rebuilds_exactly() {
    let s = bumpy();
    for pin in [false, true] {
        let out = rebuild_surface(&s, [6, 5], [3, 3], pin).unwrap();
        assert!(out.deviation <= 1e-9, "{}", out.deviation);
    }
}

#[test]
fn surface_rebuild_holds_its_boundary() {
    let s = bumpy();
    let out = rebuild_surface(&s, [4, 4], [2, 3], true).unwrap();
    let r = &out.result;
    assert_eq!(r.count(), [4, 4]);
    assert_eq!(r.degree(), [2, 3]);
    for (u, v) in [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)] {
        let uv = DVec2::new(u, v);
        assert!(r.eval(uv).distance(s.eval(uv)) <= 1e-12);
    }
    assert!(out.deviation > 0.0);
    for u in samples(30) {
        for v in samples(30) {
            let uv = DVec2::new(u, v);
            assert!(r.eval(uv).distance(s.eval(uv)) <= out.deviation * 1.1 + 1e-9);
        }
    }
}

// --- curve match ---------------------------------------------------------------

/// Checks that `c`'s derivatives at `t` are `μᵏ` times the target's for one
/// `μ`, up to `order`.
fn assert_matched(c: &BsplineCurve, t: f64, target: &Jet, order: usize) {
    let d = curve_derivatives(c, t, 3);
    assert!(close(d[0], target.point, 1e-9), "G0");
    if order == 0 {
        return;
    }
    let mu = d[1].dot(target.d1) / target.d1.length_squared();
    let mut f = 1.0;
    for k in 1..=order {
        f *= mu;
        assert!(
            close(d[k], target.derivative(k) * f, 1e-9),
            "derivative {k}: {:?} vs {:?}",
            d[k],
            target.derivative(k) * f
        );
    }
}

fn target_curve() -> BsplineCurve {
    curve(
        4,
        vec![
            DVec3::new(-4.0, 1.0, 0.0),
            DVec3::new(-3.0, 2.5, 0.5),
            DVec3::new(-2.0, 0.5, 1.0),
            DVec3::new(-1.0, -1.0, 0.2),
            DVec3::new(-0.5, 0.3, -0.4),
            DVec3::new(0.3, 0.9, 0.1),
        ],
    )
}

#[test]
fn curve_ends_match_their_targets_up_to_g3() {
    let c = wavy();
    let target = Jet::of_curve(&target_curve(), 1.0).unwrap();
    for order in 0..=3 {
        for end in [CurveEnd::Start, CurveEnd::End] {
            for keep in [false, true] {
                let m = match_curve_end(&c, end, &target, order, keep).unwrap();
                let (t, other) = match end {
                    CurveEnd::Start => (0.0, 1.0),
                    CurveEnd::End => (1.0, 0.0),
                };
                assert_matched(&m, t, &target, order);
                if keep {
                    let a = curve_derivatives(&c, other, 3);
                    let b = curve_derivatives(&m, other, 3);
                    for k in 0..=order {
                        assert!(close(a[k], b[k], 1e-9), "other end moved, order {order}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_short_low_degree_curve_is_raised_before_matching() {
    let line = curve(
        1,
        vec![DVec3::new(1.0, 0.0, 0.0), DVec3::new(5.0, 2.0, 0.0)],
    );
    let target = Jet::of_curve(&target_curve(), 1.0).unwrap();
    let m = match_curve_end(&line, CurveEnd::Start, &target, 3, true).unwrap();
    assert!(m.degree() >= 3);
    assert!(m.points().len() >= 8);
    assert_matched(&m, 0.0, &target, 3);
    assert!(m.end().distance(line.end()) < 1e-12);
    // The other end stays straight: no curvature there.
    assert!(m.curvature(1.0) < 1e-9);
}

#[test]
fn curve_match_refuses_bad_input() {
    let c = wavy();
    let target = Jet::of_curve(&target_curve(), 1.0).unwrap();
    assert_eq!(
        match_curve_end(&c, CurveEnd::Start, &target, 4, false).unwrap_err(),
        ShapeError::BadOrder { order: 4, max: 3 }
    );
    let nan = Jet {
        point: DVec3::NAN,
        ..target
    };
    assert_eq!(
        match_curve_end(&c, CurveEnd::Start, &nan, 0, false).unwrap_err(),
        ShapeError::NotFinite
    );
    let flat = Jet {
        d1: DVec3::ZERO,
        ..target
    };
    assert_eq!(
        match_curve_end(&c, CurveEnd::Start, &flat, 1, false).unwrap_err(),
        ShapeError::DegenerateTarget
    );
    let weights = vec![1.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
    let rational =
        BsplineCurve::new(3, c.knots().to_vec(), c.points().to_vec(), Some(weights)).unwrap();
    assert_eq!(
        match_curve_end(&rational, CurveEnd::Start, &target, 1, false).unwrap_err(),
        ShapeError::Rational
    );
    assert_eq!(
        Jet::of_curve(&c, f64::NAN).unwrap_err(),
        ShapeError::NotFinite
    );
}

// --- surface match --------------------------------------------------------------

/// A surface over `u ∈ [0, 1]` left of `x = 0`: x runs from -3 to 0.
fn left_patch() -> BsplineSurface {
    let s = net(3, 2, 5, 4, |i, j| {
        let (x, y) = (i as f64 * 0.75 - 3.0, j as f64 * 1.3);
        DVec3::new(x, y, 0.3 * (x * 0.8).sin() * (1.0 + 0.2 * y))
    });
    s
}

/// A surface right of `x = 0.3` over `[0, 1]²`, its u-min edge near the left
/// patch's u-max edge, with other knots along the edge.
fn right_patch() -> BsplineSurface {
    net(3, 3, 6, 5, |i, j| {
        let (x, y) = (0.3 + i as f64 * 0.6, j as f64 * 1.0);
        DVec3::new(x, y, 0.5 * (y * 0.7).cos() + 0.1 * x)
    })
}

#[test]
fn surface_edges_match_their_targets_up_to_g3() {
    let t = left_patch();
    let s = right_patch();
    for order in 0..=3 {
        let m = match_surface_edge(&s, Side::UMin, &t, Side::UMax, order, true).unwrap();
        let mut lam = None;
        for v in samples(12) {
            let a = m.ders2(DVec2::new(0.0, v));
            let b = t.ders2(DVec2::new(1.0, v));
            assert!(close(a[0], b[0], 1e-9), "G0 at {v}");
            if order >= 1 {
                let l = *lam.get_or_insert(a[1].length() / b[1].length());
                assert!(close(a[1], b[1] * l, 1e-9), "G1 at {v}");
                if order >= 2 {
                    assert!(close(a[3], b[3] * (l * l), 1e-9), "G2 at {v}");
                }
                if order >= 3 {
                    let third = |s: &BsplineSurface, u: f64| {
                        curve_derivatives(&s.iso(1, v).unwrap(), u, 3)[3]
                    };
                    let (a, b) = (third(&m, 0.0), third(&t, 1.0));
                    assert!(close(a, b * l.powi(3), 1e-8), "G3 at {v}");
                }
            }
            // The opposite edge and its cross derivatives stay.
            let o = m.ders2(DVec2::new(1.0, v));
            let w = s.ders2(DVec2::new(1.0, v));
            for k in [0, 1, 3] {
                if k == 0 || order >= 1 && k == 1 || order >= 2 {
                    assert!(close(o[k], w[k], 1e-9), "opposite edge moved at {v}");
                }
            }
        }
    }
}

#[test]
fn turned_surface_edges_match_and_read_g2() {
    // The target's edge is its v-max side, run the other way.
    let t = left_patch().transposed().reversed(0);
    let s = right_patch().transposed();
    let m = match_surface_edge(&s, Side::VMin, &t, Side::VMax, 2, false).unwrap();
    let edge = m.iso(1, 0.0).unwrap();
    let c = edge_continuity(&edge, [(&m, EdgeUv::Project), (&t, EdgeUv::Project)], 25).unwrap();
    assert!(c.gap.value <= 1e-8, "{c:?}");
    assert!(c.angle.value <= 1e-7, "{c:?}");
    assert!(c.curvature.value <= 1e-5, "{c:?}");
}

#[test]
fn a_surface_edge_matches_a_stretch_of_a_longer_target() {
    // The right patch's edge meets only y in [1, 3] of the left patch's
    // edge (y in [0, 3.9]): projected ends, as on a trimmed target.
    let t = left_patch();
    let s = right_patch();
    let on = [DVec3::new(0.2, 1.0, 0.0), DVec3::new(0.2, 3.0, 5.0)];
    let m = match_surface_edge_on(&s, Side::UMin, &t, Side::UMax, Some(on), 2, true).unwrap();
    let rim = t.iso(0, 1.0).unwrap();
    let ends = on.map(|p| rim.closest(p).1);
    let (a, b) = (m.eval(DVec2::new(0.0, 0.0)), m.eval(DVec2::new(0.0, 1.0)));
    assert!(a.distance(ends[0]) < 1e-9, "{a} {:?}", ends[0]);
    assert!(b.distance(ends[1]) < 1e-9, "{b} {:?}", ends[1]);
    assert!(
        (a.y - 1.0).abs() < 0.05 && (b.y - 3.0).abs() < 0.05,
        "{a} {b}"
    );
    let edge = m.iso(0, 0.0).unwrap();
    let c = edge_continuity(&edge, [(&m, EdgeUv::Project), (&t, EdgeUv::Project)], 25).unwrap();
    assert!(c.gap.value <= 1e-8, "{c:?}");
    assert!(c.angle.value <= 1e-7, "{c:?}");
    assert!(c.curvature.value <= 1e-5, "{c:?}");
    // The far edge stays where it was.
    for v in samples(6) {
        let o = m.eval(DVec2::new(1.0, v));
        assert!(o.distance(s.eval(DVec2::new(1.0, v))) < 1e-9);
    }
    // Both ends projected onto one point: refused.
    let one = [DVec3::new(0.0, 2.0, 0.0), DVec3::new(0.1, 2.0, 0.0)];
    assert_eq!(
        match_surface_edge_on(&s, Side::UMin, &t, Side::UMax, Some(one), 1, true).unwrap_err(),
        ShapeError::DegenerateTarget
    );
}

#[test]
fn surface_match_refuses_bad_input() {
    let (s, t) = (right_patch(), left_patch());
    assert_eq!(
        match_surface_edge(&s, Side::UMin, &t, Side::UMax, 4, false).unwrap_err(),
        ShapeError::BadOrder { order: 4, max: 3 }
    );
    let w = vec![1.5; 30];
    let r = BsplineSurface::new(
        s.degree(),
        [s.knots(0).to_vec(), s.knots(1).to_vec()],
        s.count(),
        s.points().to_vec(),
        Some(w),
    )
    .unwrap();
    assert_eq!(
        match_surface_edge(&r, Side::UMin, &t, Side::UMax, 1, false).unwrap_err(),
        ShapeError::Rational
    );
}

// --- continuity --------------------------------------------------------------------

#[test]
fn the_halves_of_a_smooth_surface_read_g2() {
    let s = bumpy();
    let (a, b) = s.split(0, 0.5).unwrap();
    let edge = s.iso(0, 0.5).unwrap();
    let c = edge_continuity(&edge, [(&a, EdgeUv::Project), (&b, EdgeUv::Project)], 20).unwrap();
    assert!(c.gap.value <= 1e-9, "{c:?}");
    assert!(c.angle.value <= 1e-8, "{c:?}");
    assert!(c.curvature.value <= 1e-6, "{c:?}");
    // With pcurves instead of projection.
    let pa = BsplineCurve2::new(
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![DVec2::new(0.5, 0.0), DVec2::new(0.5, 1.0)],
        None,
    )
    .unwrap();
    let c2 = edge_continuity(
        &edge,
        [(&a, EdgeUv::Pcurve(&pa)), (&b, EdgeUv::Pcurve(&pa))],
        20,
    )
    .unwrap();
    assert!(
        c2.gap.value <= 1e-12 && c2.curvature.value <= 1e-6,
        "{c2:?}"
    );
}

#[test]
fn a_g1_only_pair_reports_its_curvature_jump() {
    // z = u² for x in [-1, 0] meets the plane z = 0 tangentially at x = 0.
    let bend = BsplineSurface::new(
        [2, 1],
        [vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], vec![0.0, 0.0, 1.0, 1.0]],
        [3, 2],
        vec![
            DVec3::new(-1.0, 0.0, 1.0),
            DVec3::new(-1.0, 1.0, 1.0),
            DVec3::new(-0.5, 0.0, 0.0),
            DVec3::new(-0.5, 1.0, 0.0),
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ],
        None,
    )
    .unwrap();
    let flat = BsplineSurface::new(
        [1, 1],
        [vec![0.0, 0.0, 1.0, 1.0], vec![0.0, 0.0, 1.0, 1.0]],
        [2, 2],
        vec![
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
        ],
        None,
    )
    .unwrap();
    let edge = curve(1, vec![DVec3::ZERO, DVec3::Y]);
    let c = edge_continuity(
        &edge,
        [(&bend, EdgeUv::Project), (&flat, EdgeUv::Project)],
        9,
    )
    .unwrap();
    assert!(c.gap.value <= 1e-12, "{c:?}");
    assert!(c.angle.value <= 1e-9, "{c:?}");
    assert!((c.curvature.value - 1.0).abs() <= 1e-9, "{c:?}");
}

#[test]
fn curve_end_continuity_reads_g2_g1_and_cusps() {
    // y = x² in two halves, and the tangent line at x = 0.
    let left = curve(
        2,
        vec![
            DVec3::new(-1.0, 1.0, 0.0),
            DVec3::new(-0.5, 0.0, 0.0),
            DVec3::ZERO,
        ],
    );
    let right = curve(
        2,
        vec![
            DVec3::ZERO,
            DVec3::new(0.5, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
        ],
    );
    let line = curve(1, vec![DVec3::ZERO, DVec3::X]);
    let g2 = curve_end_continuity(&left, CurveEnd::End, &right, CurveEnd::Start).unwrap();
    assert!(
        g2.gap.value < 1e-15 && g2.angle.value < 1e-12 && g2.curvature.value < 1e-12,
        "{g2:?}"
    );
    let g1 = curve_end_continuity(&left, CurveEnd::End, &line, CurveEnd::Start).unwrap();
    assert!(g1.angle.value < 1e-12, "{g1:?}");
    assert!((g1.curvature.value - 1.0).abs() < 1e-12, "{g1:?}");
    let cusp =
        curve_end_continuity(&left, CurveEnd::End, &line.reversed(), CurveEnd::Start).unwrap();
    assert!(
        (cusp.angle.value - std::f64::consts::PI).abs() < 1e-12,
        "{cusp:?}"
    );
    let point = curve(1, vec![DVec3::ZERO, DVec3::ZERO]);
    assert_eq!(
        curve_end_continuity(&left, CurveEnd::End, &point, CurveEnd::Start).unwrap_err(),
        ShapeError::Degenerate
    );
}

// --- comb ------------------------------------------------------------------------------

#[test]
fn comb_samples_carry_curvature_and_normal() {
    // y = x² over [-1, 1]: curvature 2 at the vertex, normal +y.
    let parabola = curve(
        2,
        vec![
            DVec3::new(-1.0, 1.0, 0.0),
            DVec3::new(0.0, -1.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
        ],
    );
    let comb = curvature_comb(&parabola, 4).unwrap();
    assert_eq!(comb.len(), 5);
    let mid = comb[2];
    assert!((mid.t - 0.5).abs() < 1e-15);
    assert!(mid.point.distance(DVec3::ZERO) < 1e-15);
    assert!((mid.curvature - 2.0).abs() < 1e-12, "{mid:?}");
    assert!(mid.normal.distance(DVec3::Y) < 1e-12);
    let line = curve(1, vec![DVec3::ZERO, DVec3::X]);
    for s in curvature_comb(&line, 3).unwrap() {
        assert_eq!(s.curvature, 0.0);
        assert_eq!(s.normal, DVec3::ZERO);
    }
    let generic = comb_samples(|t| parabola.ders(t), [0.0, 1.0], 3).unwrap();
    assert_eq!(generic.len(), 3);
    assert!((generic[1].curvature - 2.0).abs() < 1e-12);
    assert_eq!(
        comb_samples(|t| parabola.ders(t), [f64::NAN, 1.0], 3).unwrap_err(),
        ShapeError::NotFinite
    );
}

/// A curve may leave the junction at 90° or more from the target, so the
/// tangent's sign is not that of the curve's own tangent. Matching to the
/// target's end orients by the junction: angle 0 at any turn, whichever ends
/// meet.
#[test]
fn a_match_at_a_sharp_turn_continues_the_target() {
    // The target arrives at the origin along +x.
    let target = curve(
        3,
        vec![
            DVec3::new(-4.0, 0.0, 0.0),
            DVec3::new(-3.0, 0.4, 0.0),
            DVec3::new(-1.0, 0.1, 0.0),
            DVec3::ZERO,
        ],
    );
    // Curves leaving the origin at about 135° and 96° from the target's
    // arriving tangent.
    let back = curve(
        3,
        vec![
            DVec3::ZERO,
            DVec3::new(-1.0, 1.1, 0.0),
            DVec3::new(-1.0, 3.0, 0.0),
            DVec3::new(0.0, 4.0, 0.0),
        ],
    );
    let square = curve(
        3,
        vec![
            DVec3::ZERO,
            DVec3::new(0.0, 1.0, 0.0),
            DVec3::new(1.0, 3.0, 0.0),
            DVec3::new(2.0, 4.0, 0.0),
        ],
    );
    for c in [back, square] {
        for order in 1..=2 {
            for keep in [false, true] {
                // Curve start on target end.
                let m = match_curve_to(&c, CurveEnd::Start, &target, CurveEnd::End, order, keep)
                    .unwrap();
                let r = curve_end_continuity(&target, CurveEnd::End, &m, CurveEnd::Start).unwrap();
                assert!(r.gap.value < 1e-9 && r.angle.value < 1e-9, "{r:?}");
                if order == 2 {
                    assert!(r.curvature.value < 1e-6, "{r:?}");
                }
                // Curve end on target end.
                let cr = c.reversed();
                let m = match_curve_to(&cr, CurveEnd::End, &target, CurveEnd::End, order, keep)
                    .unwrap();
                let r = curve_end_continuity(&target, CurveEnd::End, &m, CurveEnd::End).unwrap();
                assert!(r.angle.value < 1e-9, "{r:?}");
                // Curve start on target start.
                let tr = target.reversed();
                let m =
                    match_curve_to(&c, CurveEnd::Start, &tr, CurveEnd::Start, order, keep).unwrap();
                let r = curve_end_continuity(&tr, CurveEnd::Start, &m, CurveEnd::Start).unwrap();
                assert!(r.angle.value < 1e-9, "{r:?}");
            }
        }
    }
    // The oriented jet of a reversed curve's start is its end's jet.
    let a = Jet::leaving(&target, CurveEnd::End).unwrap();
    let b = Jet::leaving(&target.reversed(), CurveEnd::Start).unwrap();
    for k in 0..=3 {
        assert!(close(a.derivative(k), b.derivative(k), 1e-9), "{k}");
    }
}

/// A surface with no normal along the edge is an error, not a perfect G1 (angle
/// 0).
#[test]
fn continuity_without_a_normal_is_undefined() {
    // S(u, v) = (u + v, 0, 0): flat to a line, no normal anywhere.
    let k = vec![0.0, 0.0, 1.0, 1.0];
    let pts = vec![
        DVec3::ZERO,
        DVec3::new(1.0, 0.0, 0.0),
        DVec3::new(1.0, 0.0, 0.0),
        DVec3::new(2.0, 0.0, 0.0),
    ];
    let flat = BsplineSurface::new([1, 1], [k.clone(), k.clone()], [2, 2], pts, None).unwrap();
    let edge = BsplineCurve::new(1, k.clone(), vec![DVec3::ZERO, DVec3::X], None).unwrap();
    let pc = BsplineCurve2::new(1, k, vec![DVec2::ZERO, DVec2::X], None).unwrap();
    let r = edge_continuity(
        &edge,
        [(&flat, EdgeUv::Pcurve(&pc)), (&flat, EdgeUv::Pcurve(&pc))],
        5,
    );
    assert!(
        matches!(r, Err(ShapeError::UndefinedNormal { .. })),
        "{r:?}"
    );
}

// --- rate of the bend (G3) -----------------------------------------------------

/// A patch of degree 5 across and along, not flat anywhere.
fn quintic() -> BsplineSurface {
    net(5, 5, 6, 6, |i, j| {
        let (x, y) = (i as f64 * 8.0, j as f64 * 6.0);
        DVec3::new(x, y, 2.0 * (x * 0.09).sin() + 0.02 * y * y - 0.01 * x * y)
    })
}

/// One patch cut in two, rows of one half pulled about. Matched with G3 to the
/// other half it reads as one with it; with G2 the rate of the bend differs.
/// Where the first two rows are the old ones the speed over the edge is too, and
/// it is the patch again.
#[test]
fn a_disturbed_half_is_healed_up_to_the_rate_of_its_bend() {
    let (left, right) = quintic().split(0, 0.5).unwrap();
    let [nu, nv] = right.count();
    let pulled = |rows: [f64; 4]| {
        let mut points = right.points().to_vec();
        for (i, by) in rows.into_iter().enumerate() {
            for j in 0..nv {
                points[i * nv + j].z += by * (1.0 + 0.1 * j as f64);
            }
        }
        let knots = [right.knots(0).to_vec(), right.knots(1).to_vec()];
        BsplineSurface::new(right.degree(), knots, [nu, nv], points, None).unwrap()
    };
    let bad = pulled([0.0, 0.0, 0.9, -0.5]);
    let back = match_surface_edge(&bad, Side::UMin, &left, Side::UMax, 3, false).unwrap();
    let off = back.points().iter().zip(right.points());
    let off = off.map(|(a, b)| a.distance(*b)).fold(0.0, f64::max);
    assert!(off < 1e-9, "{off}");
    let bad = pulled([0.4, -0.7, 0.9, -0.5]);
    let edge = left.iso(0, left.domain()[0][1]).unwrap();
    let read = |s: &BsplineSurface| {
        edge_continuity(&edge, [(&left, EdgeUv::Project), (s, EdgeUv::Project)], 15).unwrap()
    };
    assert!(read(&bad).gap.value > 0.3);
    let three = match_surface_edge(&bad, Side::UMin, &left, Side::UMax, 3, false).unwrap();
    let c = read(&three);
    assert!(c.gap.value <= 1e-9 && c.angle.value <= 1e-9, "{c:?}");
    assert!(
        c.curvature.value <= 1e-7 && c.rate.unwrap().value <= 1e-5,
        "{c:?}"
    );
    let two = match_surface_edge(&bad, Side::UMin, &left, Side::UMax, 2, false).unwrap();
    let c = read(&two);
    assert!(
        c.curvature.value <= 1e-7 && c.rate.unwrap().value > 0.05,
        "{c:?}"
    );
}

/// The rate at which a section bends, by hand: over the parabolic trough
/// `z = x²/2 + a x³/6` the bend at x = 0 is 1 and changes by `a`; for the
/// trough run through at another speed it is the same.
#[test]
fn the_rate_of_a_section_is_that_of_its_height() {
    // The control values of x²/2 + a x³/6 over [p, q], by the polar form.
    let trough = |a: f64, [p, q]: [f64; 2]| {
        let at = |r: f64, s: f64, t: f64| {
            let z = (r * s + s * t + t * r) / 6.0 + a * r * s * t / 6.0;
            ((r + s + t) / 3.0, z)
        };
        let four = [at(p, p, p), at(p, p, q), at(p, q, q), at(q, q, q)];
        net(3, 1, 4, 2, move |i, j| {
            let (x, z) = four[i];
            DVec3::new(x, j as f64, z)
        })
    };
    let edge = curve(1, vec![DVec3::ZERO, DVec3::Y]);
    let read = |a: &BsplineSurface, b: &BsplineSurface| {
        let c = edge_continuity(&edge, [(a, EdgeUv::Project), (b, EdgeUv::Project)], 5).unwrap();
        assert!(c.curvature.value < 1e-9, "{c:?}");
        c.rate.unwrap().value
    };
    let left = trough(0.5, [-1.0, 0.0]);
    assert!(read(&left, &trough(0.5, [0.0, 0.4])) < 1e-7);
    // 0.5 and -0.3 against the square of the bend, 1.
    let off = read(&left, &trough(-0.3, [0.0, 0.4]));
    assert!((off - 0.8).abs() < 1e-7, "{off}");
}

/// The same along curves: two arcs of a circle, and a circle met by a curve
/// with its curvature alone.
#[test]
fn the_rate_of_a_curve_is_read_at_its_end() {
    let target = target_curve();
    let [_, end] = target.domain();
    let jet = Jet::of_curve(&target, end).unwrap();
    for (order, met) in [(2, false), (3, true)] {
        let c = match_curve_end(&wavy(), CurveEnd::Start, &jet, order, false).unwrap();
        let r = curve_end_continuity(&target, CurveEnd::End, &c, CurveEnd::Start).unwrap();
        assert!(r.curvature.value < 1e-6, "{r:?}");
        let rate = r.rate.unwrap().value;
        assert_eq!(rate < 1e-5, met, "G{order}: {rate}");
    }
}

/// A sheet straight along y with these places (x, z) across it.
fn straight(across: &[(f64, f64)]) -> BsplineSurface {
    let p = across.len() - 1;
    net(p, 1, p + 1, 2, |i, j| {
        let (x, z) = across[i];
        DVec3::new(x, 30.0 * j as f64, z)
    })
}

/// A flat sheet of degree 5, 50 long, onto the end of `0.01 x² + 0.0002 x³`,
/// 20 long: the k-th cross derivative of the target counts 2.5^k times.
#[test]
fn a_flat_sheet_takes_the_bend_and_its_rate_from_a_shorter_one() {
    let third = 20.0 / 3.0;
    let target = straight(&[
        (-20.0, 2.4),
        (-2.0 * third, 4.0 / 3.0),
        (-third, 0.0),
        (0.0, 0.0),
    ]);
    let flat: Vec<(f64, f64)> = (0..6).map(|k| (10.0 * f64::from(k), 0.0)).collect();
    let flat = straight(&flat);
    let edge = curve(1, vec![DVec3::ZERO, DVec3::Y * 30.0]);
    for (order, heights, rate) in [
        (1, [0.0; 6], 1.0),
        (2, [0.0, 0.0, 2.5, 0.0, 0.0, 0.0], 4.0 / 3.0),
        (3, [0.0, 0.0, 2.5, 10.0, 0.0, 0.0], 0.0),
    ] {
        let made =
            match_surface_edge(&flat, Side::UMin, &target, Side::UMax, order, false).unwrap();
        for (i, z) in heights.into_iter().enumerate() {
            for j in 0..2 {
                let want = DVec3::new(10.0 * i as f64, 30.0 * j as f64, z);
                assert!(made.point(i, j).distance(want) < 1e-9, "{order}: {i} {j}");
            }
        }
        let faces = [(&target, EdgeUv::Project), (&made, EdgeUv::Project)];
        let read = edge_continuity(&edge, faces, 5)
            .unwrap()
            .rate
            .unwrap()
            .value;
        assert!((read - rate).abs() < 1e-6, "{order}: {read}");
    }
}

/// The difference of two rates, against the larger of the rates and the
/// squares of the bends: `b x² + c x³` on both sides of x = 0.
#[test]
fn rates_are_read_with_their_sign_and_beside_the_bend() {
    let height = |b: f64, c: f64, [p, q]: [f64; 2]| {
        let at = |r: f64, s: f64, t: f64| {
            let z = b * (r * s + s * t + t * r) / 3.0 + c * r * s * t;
            ((r + s + t) / 3.0, z)
        };
        straight(&[at(p, p, p), at(p, p, q), at(p, q, q), at(q, q, q)])
    };
    let edge = curve(1, vec![DVec3::ZERO, DVec3::Y * 30.0]);
    for (b, c1, c2, want) in [
        (0.01, 2e-4, -1e-4, 1.5),
        (0.01, 2e-4, 2e-4, 0.0),
        (0.01, 1e-5, 0.0, 0.15),
        (0.0, 1e-4, -1e-4, 2.0),
    ] {
        let (left, right) = (height(b, c1, [-20.0, 0.0]), height(b, c2, [0.0, 35.0]));
        let faces = [(&left, EdgeUv::Project), (&right, EdgeUv::Project)];
        let read = edge_continuity(&edge, faces, 5)
            .unwrap()
            .rate
            .unwrap()
            .value;
        assert!((read - want).abs() < 1e-6, "{b} {c1} {c2}: {read}");
    }
}

/// A patch cut at 0.4, its far piece spoilt: with its first two rows as they
/// were it comes back; with the second row 1.2 times as far off it is met as
/// well, but as another patch.
#[test]
fn a_spoilt_piece_comes_back_while_it_keeps_its_speed() {
    let whole = net(5, 2, 6, 3, |i, j| {
        let (a, b) = (i as f64, j as f64);
        let odd = if i % 2 == 1 { 0.5 * b } else { 0.0 };
        DVec3::new(12.0 * a, 3.0 * (1.1 * a + 0.4 * b).sin() + odd, 0.0)
    });
    // It lies in a plane: turned out of it, with a second coordinate to be a
    // surface.
    let lifted = |s: &BsplineSurface| {
        let points = s.points().iter().enumerate();
        let points = points.map(|(k, p)| DVec3::new(p.x, 15.0 * (k % 3) as f64, p.y));
        let knots = [s.knots(0).to_vec(), s.knots(1).to_vec()];
        BsplineSurface::new(s.degree(), knots, s.count(), points.collect(), None).unwrap()
    };
    let whole = lifted(&whole);
    let (near, far) = whole.split(0, 0.4).unwrap();
    let spoilt = |stretch: f64| {
        let mut points = far.points().to_vec();
        for j in 0..3 {
            points[2 * 3 + j].z += 0.7;
            points[3 * 3 + j].z -= 0.4;
            let first = points[j];
            points[3 + j] = first + (points[3 + j] - first) * stretch;
        }
        let knots = [far.knots(0).to_vec(), far.knots(1).to_vec()];
        BsplineSurface::new(far.degree(), knots, far.count(), points, None).unwrap()
    };
    let edge = near.iso(0, near.domain()[0][1]).unwrap();
    for (stretch, comes_back) in [(1.0, true), (1.2, false)] {
        let made =
            match_surface_edge(&spoilt(stretch), Side::UMin, &near, Side::UMax, 3, false).unwrap();
        let off = made.points().iter().zip(far.points());
        let off = off.map(|(a, b)| a.distance(*b)).fold(0.0, f64::max);
        assert_eq!(off < 1e-9, comes_back, "{stretch}: {off}");
        let faces = [(&near, EdgeUv::Project), (&made, EdgeUv::Project)];
        let read = edge_continuity(&edge, faces, 9).unwrap();
        assert!(read.gap.value < 1e-9 && read.rate.unwrap().value < 1e-5);
    }
}
