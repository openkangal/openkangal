// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surfaces and curves run on with a bend that fades out, and by their own
//! equation, against numbers worked out by hand.

use super::*;
use crate::body::{surface_patch, wire};
use crate::bspline::{BsplineCurve, BsplineSurface, FitTarget, KnotSpace};
use crate::curve::{Circle, Curve};
use std::sync::Arc;

fn on(length: f64, bending: Bending) -> ExtrapolateSpec<'static> {
    ExtrapolateSpec {
        limit: Limit::Length(length),
        continuity: Continuity::Curvature,
        bending,
        extremities: Extremities::Normal,
        assemble: false,
    }
}

/// From an arc of radius 50 over 20: the way turns by 0.2 rad, half of what
/// the circle would, rises 2.6545 and goes 19.7872 along.
#[test]
fn a_bend_that_fades_out() {
    let arc = Curve::Circle(Circle {
        center: DVec3::Y * 50.0,
        x: DVec3::X,
        y: DVec3::Y,
        radius: 50.0,
    });
    let bottom = -std::f64::consts::FRAC_PI_2;
    let body = wire(&[(arc, [bottom - 0.5, bottom])]).unwrap();
    let made = extrapolate_curve(&body, DVec3::ZERO, &on(20.0, Bending::Fading)).unwrap();
    let e = &made.body.edges[0];
    let (end, way) = (e.eval(e.t1), e.curve.d1(e.t1).normalize());
    assert!((end.x - 19.7872).abs() < 1e-4, "{end}");
    assert!((end.y - 2.6545).abs() < 1e-4, "{end}");
    assert!((way.y.atan2(way.x) - 0.2).abs() < 1e-4, "{way}");
}

/// A cubic over 30 mm goes on as the same cubic.
#[test]
fn a_free_curve_goes_on_by_itself() {
    let net = [(0.0, 0.0), (10.0, 8.0), (20.0, 9.0), (30.0, 4.0)];
    let net = net.map(|(x, y)| DVec3::new(x, y, 0.0)).to_vec();
    let curve = Curve::Bspline(Arc::new(BsplineCurve::bezier(net, None).unwrap()));
    let body = wire(&[(curve, [0.0, 1.0])]).unwrap();
    let height = |x: f64| {
        let (t, r) = (x / 30.0, 1.0 - x / 30.0);
        24.0 * t * r * r + 27.0 * t * t * r + 4.0 * t * t * t
    };
    let near = DVec3::new(30.0, 4.0, 0.0);
    let made = extrapolate_curve(&body, near, &on(6.0, Bending::Own)).unwrap();
    let e = &made.body.edges[0];
    for k in 0..=10 {
        let p = e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 10.0);
        assert!((p.y - height(p.x)).abs() < 1e-10, "{p}");
    }
    let long = crate::wireframe::length(&e.curve, e.t0, e.t1);
    assert!((long - 6.0).abs() < 1e-5, "{long}");
    let far = extrapolate_curve(&body, near, &on(30.0, Bending::Own));
    assert!(matches!(far, Err(ExtrapolateError::TooFar)), "{far:?}");
}

/// A trough `z = x^2 / 50` goes on as the same trough, and only a short way.
#[test]
fn a_free_surface_goes_on_by_itself() {
    let point = |uv: DVec2| DVec3::new(uv.x, uv.y, uv.x * uv.x / 50.0);
    let target = FitTarget {
        point: &point,
        weight: None,
    };
    let space = |b: f64| KnotSpace::uniform(3, 0.0, b, 1, false).unwrap();
    let fit = BsplineSurface::approximate(&target, space(40.0), space(30.0), 1e-9).unwrap();
    let skin = Surface::Bspline(Arc::new(fit.surface));
    let sheet = surface_patch(&skin, [0.0, 40.0], [0.0, 30.0]).unwrap();
    let side = (sheet.free_edges().into_iter())
        .find(|&e| {
            let e = &sheet.edges[e];
            [e.t0, e.t1]
                .iter()
                .all(|&t| (e.eval(t).x - 40.0).abs() < 1e-6)
        })
        .unwrap();
    let made = extrapolate_sheet(&sheet, &[side], &on(5.0, Bending::Own)).unwrap();
    let e = &made.body;
    let ends = e.edges.iter().flat_map(|e| [e.eval(e.t0), e.eval(e.t1)]);
    for p in ends {
        assert!((p.z - p.x * p.x / 50.0).abs() < 1e-6, "{p}");
        assert!(p.x > 40.0 - 1e-6 && p.x < 45.0);
    }
    let far = extrapolate_sheet(&sheet, &[side], &on(40.0, Bending::Own));
    assert!(matches!(far, Err(ExtrapolateError::TooFar)));
}
