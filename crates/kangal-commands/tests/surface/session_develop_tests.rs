// SPDX-License-Identifier: AGPL-3.0-or-later
//! Develop (docs/design/develop.md): a hook wrapped round a tube and unrolled.

use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::{DVec2, DVec3};

/// A tube of radius `r` about z, `h` high.
fn tube(s: &mut Session, r: f64, h: f64) -> FeatureId {
    let center = v(0.0, 0.0);
    wall(
        s,
        "xy plane",
        &[SketchEntity::Circle { center, radius: r }],
        h,
    )
}

#[test]
fn a_hook_wrapped_round_a_tube_unrolls_to_its_length() {
    let mut s = Session::new();
    let body = tube(&mut s, 10.0, 40.0);
    // 15 round the tube, then 8 up. The sketch's origin is on the axis.
    let hook = run_of_lines(&[v(0.0, 5.0), v(15.0, 5.0), v(15.0, 13.0)]);
    let hook = sketch_on(&mut s, "yz plane", &hook);
    assert!(s.run("gsd_develop"));
    s.click(hook, false);
    s.click_sub(body, crate::naming::SubRef::Face(0), false);
    let round = ok(&mut s);
    let long = wire_length(&s, round);
    assert!((long - 23.0).abs() < 1e-4, "{long}");
    let mut ends = Vec::new();
    for e in &wire(&s, round).edges {
        for k in 0..=8 {
            let p = e.curve.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 8.0);
            let r = DVec2::new(p.x, p.y).length();
            assert!((r - 10.0).abs() < 1e-5, "{p} is {r} from the axis");
            ends.push(p);
        }
    }
    // It turns by 15 / 10 of a radian.
    let angle = |p: DVec3| p.y.atan2(p.x);
    let low = ends.iter().map(|&p| angle(p)).fold(f64::INFINITY, f64::min);
    let high = ends
        .iter()
        .map(|&p| angle(p))
        .fold(f64::NEG_INFINITY, f64::max);
    assert!((high - low - 1.5).abs() < 1e-5, "{low} to {high}");
    round_trip(&mut s, round);
    // And back into a plane.
    assert!(s.run("gsd_develop"));
    s.set_field("f_develop_way", choice(1));
    s.click(round, false);
    s.click_sub(body, crate::naming::SubRef::Face(0), false);
    let flat = ok(&mut s);
    let long = wire_length(&s, flat);
    assert!((long - 23.0).abs() < 1e-4, "{long}");
    let corners: Vec<DVec3> = (wire(&s, flat).edges.iter())
        .flat_map(|e| [e.curve.eval(e.t0), e.curve.eval(e.t1)])
        .collect();
    let far = (corners.iter())
        .flat_map(|a| corners.iter().map(move |b| a.distance(*b)))
        .fold(0.0, f64::max);
    assert!((far - 15.0f64.hypot(8.0)).abs() < 1e-4, "{far}");
}

#[test]
fn a_ball_is_not_developed() {
    let mut s = Session::new();
    let line = sketch_on(
        &mut s,
        "yz plane",
        &run_of_lines(&[v(0.0, 0.0), v(5.0, 0.0)]),
    );
    let center = point_at(&mut s, p3(0.0, 0.0, 0.0));
    assert!(s.run("gsd_sphere"));
    s.click(center, false);
    let ball = ok(&mut s);
    assert!(s.run("gsd_develop"));
    s.click(line, false);
    s.click_sub(ball, crate::naming::SubRef::Face(0), false);
    refused(&mut s, "err_develop_surface");
}

/// A spline through `points`.
fn spline(s: &mut Session, points: &[DVec3]) -> FeatureId {
    let points: Vec<FeatureId> = points.iter().map(|&p| point_at(s, p)).collect();
    assert!(s.run("gsd_spline"));
    for p in points {
        s.click(p, false);
    }
    ok(s)
}

/// The surface between two curves.
fn ruled(s: &mut Session, a: FeatureId, b: FeatureId) -> FeatureId {
    assert!(s.run("gsd_multi_sections"));
    s.click(a, false);
    s.click(b, false);
    ok(s)
}

#[test]
fn a_ruled_surface_is_unrolled_and_a_twisted_one_refused() {
    let mut s = Session::new();
    // A hood: the upper curve is the lower one drawn together to a point
    // above, so every line between them runs to that point.
    let low = [
        p3(-30.0, 0.0, 0.0),
        p3(-18.0, 17.0, 0.0),
        p3(5.0, 24.0, 0.0),
        p3(30.0, 6.0, 0.0),
    ];
    let high = low.map(|p| p * 0.6 + DVec3::Z * 30.0);
    let (low, high) = (spline(&mut s, &low), spline(&mut s, &high));
    let hood = ruled(&mut s, low, high);
    assert!(s.run("gsd_develop"));
    s.set_field("f_develop_way", choice(1));
    s.click(low, false);
    s.click_sub(hood, crate::naming::SubRef::Face(0), false);
    let flat = ok(&mut s);
    let (is, was) = (wire_length(&s, flat), wire_length(&s, low));
    assert!((is - was).abs() < 1e-4 * was, "{is} {was}");
    // The flat side lies in one plane.
    let along = |s: &Session, id| {
        let e = &wire(s, id).edges[0];
        [0.0, 0.25, 0.5, 0.75, 1.0].map(|k| e.curve.eval(e.t0 + (e.t1 - e.t0) * k))
    };
    let made = along(&s, flat);
    let normal = (made[1] - made[0]).cross(made[4] - made[0]).normalize();
    assert!(made.iter().all(|p| (*p - made[0]).dot(normal).abs() < 1e-4));
    round_trip(&mut s, flat);
    // Two lines that are not in one plane.
    let low = spline(&mut s, &[p3(100.0, 0.0, 0.0), p3(140.0, 0.0, 0.0)]);
    let high = spline(&mut s, &[p3(100.0, -10.0, 40.0), p3(140.0, 10.0, 40.0)]);
    let twisted = ruled(&mut s, low, high);
    assert!(s.run("gsd_develop"));
    s.set_field("f_develop_way", choice(1));
    s.click(low, false);
    s.click_sub(twisted, crate::naming::SubRef::Face(0), false);
    refused(&mut s, "err_develop_stretch");
}
