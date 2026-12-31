// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sweeps and sections with hold (docs/design/surface-options.md §23): a
//! profile that comes to its guide by itself, values at points, folded places,
//! joints paired, fewer control points.

use crate::command::{FieldValue, Unit};
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec2;
use kangal_kernel::surface::Surface;
use std::f64::consts::PI;

fn arc(center: DVec2, radius: f64, start: f64, end: f64) -> SketchEntity {
    SketchEntity::Arc {
        center,
        start: center + radius * DVec2::from_angle(start),
        end: center + radius * DVec2::from_angle(end),
    }
}

/// Straight 40, a half turn of radius 12, straight 40.
fn bow(s: &mut Session) -> FeatureId {
    let mut curves = run_of_lines(&[v(-40.0, 0.0), v(0.0, 0.0)]);
    curves.push(arc(v(0.0, 12.0), 12.0, -0.5 * PI, 0.5 * PI));
    curves.extend(run_of_lines(&[v(0.0, 24.0), v(-40.0, 24.0)]));
    sketch_on(s, "xy plane", &curves)
}

fn shown(s: &Session, key: &str) -> Option<FieldValue> {
    let rows = s.dialog().expect("a dialog");
    rows.iter().find(|f| f.key == key).map(|f| f.value)
}

#[track_caller]
fn length(s: &Session, key: &str) -> f64 {
    match shown(s, key) {
        Some(FieldValue::Reading {
            value,
            unit: Unit::Length,
            ..
        }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

/// The control points of a sheet.
fn points(s: &Session, f: FeatureId) -> usize {
    let faces = sheet(s, f).faces.iter();
    faces
        .map(|f| match &f.surface {
            Surface::Bspline(b) => b.count()[0] * b.count()[1],
            other => panic!("no patch: {other:?}"),
        })
        .sum()
}

#[test]
fn a_profile_drawn_elsewhere_comes_to_the_guide() {
    let mut s = Session::new();
    let guide = bow(&mut s);
    // Drawn level and far off: 6 wide, 4 high.
    let around = [
        v(100.0, 50.0),
        v(106.0, 50.0),
        v(106.0, 54.0),
        v(100.0, 54.0),
        v(100.0, 50.0),
    ];
    let profile = sketch_on(&mut s, "xy plane", &run_of_lines(&around));
    let anchor = point_at(&mut s, p3(103.0, 50.0, 0.0));
    assert!(s.run("gsd_sweep"));
    s.click(profile, false);
    s.click(guide, false);
    s.set_field("f_gsd_sweep_moved", FieldValue::Bool(true));
    into_box(&mut s, "f_gsd_sweep_anchor");
    s.click(anchor, false);
    let sweep = ok(&mut s);
    let all = sheet(&s, sweep).vertices.clone();
    let start: Vec<_> = all.iter().filter(|p| (p.x + 40.0).abs() < 1e-6).collect();
    // Both ends lie at x = -40, 24 apart; what was up in the drawing is up.
    assert_eq!(start.len(), 8);
    for p in start {
        let y = p.y.min((p.y - 24.0).abs()).abs();
        near(y, 3.0);
        assert!(p.z.abs() < 1e-6 || (p.z - 4.0).abs() < 1e-6, "{p}");
    }
    round_trip(&mut s, sweep);
}

#[test]
fn a_radius_follows_the_points_along_the_guide() {
    let mut s = Session::new();
    let guide = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(0.0, 0.0), v(80.0, 0.0)]),
    );
    let places = [0.0, 40.0, 80.0].map(|x| point_at(&mut s, p3(x, 0.0, 0.0)));
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(2));
    s.set_field("f_gsd_sweep_subtype", choice(3));
    s.click(guide, false);
    into_box(&mut s, "f_gsd_sweep_places");
    for p in places {
        s.click(p, false);
    }
    for (k, r) in [(1, 5.0), (2, 10.0), (3, 10.0)] {
        s.set_field("f_gsd_sweep_place", whole_number(k));
        s.set_field("f_gsd_sweep_place_radius", FieldValue::Length(r));
    }
    let sweep = ok(&mut s);
    let mut most: f64 = 0.0;
    for f in &sheet(&s, sweep).faces {
        let Surface::Bspline(b) = &f.surface else {
            panic!("a patch")
        };
        let [u, w] = b.domain();
        for i in 0..=10 {
            for j in 0..=20 {
                let at = |r: [f64; 2], k: i32, n: f64| r[0] + (r[1] - r[0]) * f64::from(k) / n;
                let p = b.eval(DVec2::new(at(u, i, 10.0), at(w, j, 20.0)));
                let r = p.y.hypot(p.z);
                most = most.max(r);
                // Up by a monotone cubic, then level.
                let t = (p.x / 40.0).clamp(0.0, 1.0);
                let want = 5.0 + 5.0 * (t * t * (3.0 - 2.0 * t) + t * (1.0 - t) * (1.0 - t));
                assert!((r - want).abs() < 2e-3, "{r} for {want} at {}", p.x);
            }
        }
    }
    assert!(most < 10.0 + 2e-3);
    round_trip(&mut s, sweep);
}

#[test]
fn folded_places_are_told_and_left_out() {
    let mut s = Session::new();
    let guide = bow(&mut s);
    let origin = point_at(&mut s, p3(0.0, 0.0, 0.0));
    let line = run_of_lines(&[v(-3.0, 0.0), v(15.0, 0.0)]);
    let profile = sketch_on(&mut s, "yz plane", &line);
    assert!(s.run("gsd_sweep"));
    s.click(profile, false);
    s.click(guide, false);
    s.set_field("f_gsd_sweep_moved", FieldValue::Bool(true));
    into_box(&mut s, "f_gsd_sweep_anchor");
    s.click(origin, false);
    s.set_field("f_gsd_sweep_leave_folds", FieldValue::Bool(true));
    assert!(matches!(
        shown(&s, "f_gsd_sweep_folds"),
        Some(FieldValue::Count(1))
    ));
    assert!((length(&s, "f_gsd_sweep_fold_has") - 12.0).abs() < 1e-3);
    assert!((length(&s, "f_gsd_sweep_fold_needs") - 15.0).abs() < 1e-3);
    let sweep = ok(&mut s);
    // The two straight parts.
    assert_eq!(sheet(&s, sweep).faces.len(), 2);
    round_trip(&mut s, sweep);
}

/// A level plane at height `z`.
fn level(s: &mut Session, z: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_plane"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(z));
    ok(s)
}

/// Two half circles of radius 10 about places `2 half` apart and the lines
/// between.
fn stadium(half: f64) -> Vec<SketchEntity> {
    let line = |a, b| SketchEntity::Line { a, b };
    vec![
        line(v(-half, -10.0), v(half, -10.0)),
        arc(v(half, 0.0), 10.0, -0.5 * PI, 0.5 * PI),
        line(v(half, 10.0), v(-half, 10.0)),
        arc(v(-half, 0.0), 10.0, 0.5 * PI, 1.5 * PI),
    ]
}

#[test]
fn sections_with_unlike_joints_are_paired_and_made_lighter() {
    let mut s = Session::new();
    let low = sketch_on(&mut s, "xy plane", &stadium(10.0));
    level(&mut s, 30.0);
    let name = s.cx.doc.state.features.last().unwrap().name.clone();
    let high = sketch_on(&mut s, &name, &stadium(20.0));
    assert!(s.run("gsd_multi_sections"));
    s.click(low, false);
    s.click(high, false);
    // Tangency then curvature: every straight meets a straight.
    s.set_field("f_gsd_ms_coupling", choice(2));
    s.set_field("f_gsd_lighter", FieldValue::Length(0.01));
    assert!(length(&s, "f_gsd_lighter_bound") <= 0.01);
    let loft = ok(&mut s);
    assert_eq!(sheet(&s, loft).vertices.len(), 8);
    for p in &sheet(&s, loft).vertices {
        let half = if p.z < 15.0 { 10.0 } else { 20.0 };
        near(p.x.abs(), half);
        near(p.y.abs(), 10.0);
    }
    let light = points(&s, loft);
    s.activate(loft);
    s.set_field("f_gsd_lighter", FieldValue::Length(0.0));
    let full = ok(&mut s);
    assert!(light <= points(&s, full), "{light}");
    round_trip_of_edit(&mut s, full);
}
