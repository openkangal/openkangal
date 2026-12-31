// SPDX-License-Identifier: AGPL-3.0-or-later
//! Limits and values at the cursor of the surface analyses
//! (docs/design/gsd-offset-extrapolate-blend.md §5).

use crate::command::FieldValue;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use kangal_kernel::geom::Ray;

#[test]
fn a_tube_is_read_at_the_cursor_and_coloured_by_a_radius() {
    let mut s = Session::new();
    // Half a tube of radius 25 about z.
    let arc = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(25.0, 0.0),
        end: v(-25.0, 0.0),
    };
    let tube = wall(&mut s, "xy plane", &[arc], 30.0);
    assert!(s.run("gsd_curvature_analysis"));
    s.click(tube, false);
    let ray = Ray {
        origin: p3(3.0, 80.0, 10.0),
        dir: p3(0.0, -1.0, 0.0),
    };
    let text = s.read_at(&ray).expect("the tube lies under the cursor");
    assert!(text.contains("R 25"), "{text}");
    let beside = Ray {
        origin: p3(60.0, 80.0, 10.0),
        ..ray
    };
    assert_eq!(s.read_at(&beside), None);

    let reds = |s: &Session| {
        let overlay = s.overlay();
        let all = overlay.shaded.iter().flat_map(|(_, c)| c.iter());
        all.clone().filter(|c| c[0] > 200).count() as f64 / all.count() as f64
    };
    s.set_field("f_an_curvature_type", choice(4));
    s.set_field("f_an_radius_limit", FieldValue::Length(24.0));
    assert_eq!(reds(&s), 0.0);
    s.set_field("f_an_radius_limit", FieldValue::Length(26.0));
    assert_eq!(reds(&s), 1.0);
    s.cancel();

    // The draft at the cursor: 30 degrees round from the x axis, pulled
    // along it.
    assert!(s.run("gsd_draft_analysis"));
    s.click(tube, false);
    into_box(&mut s, "f_an_direction");
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    let at = p3(25.0 * 0.5, 80.0, 10.0);
    let text = s.read_at(&Ray { origin: at, ..ray }).unwrap();
    assert!(text.contains("30"), "{text}");
}

/// A Draft Analysis kept in the tree: a file, undo and a double-click give
/// it back as it was, and without its surface it says so.
#[test]
fn an_analysis_is_kept_in_the_tree() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 0.0), v(40.0, 0.0)]);
    let flat = wall(&mut s, "xy plane", &line, 20.0);
    assert!(s.run("gsd_draft_analysis"));
    s.set_field("f_an_keep", FieldValue::Bool(true));
    refused(&mut s, "err_an_keep_empty");
    s.click(flat, false);
    s.set_field("f_an_draft_limit", FieldValue::Angle(0.2));
    let kept = ok(&mut s);
    assert_eq!(s.cx.doc.feature(kept).unwrap().name, "Draft Analysis.1");
    round_trip(&mut s, kept);
    s.activate(kept);
    assert_eq!(s.active_id(), Some("gsd_draft_analysis"));
    assert!(!s.overlay().shaded.is_empty());
    let limit = |s: &Session| s.dialog_row("f_an_draft_limit").map(|f| f.value);
    assert_eq!(limit(&s), Some(FieldValue::Angle(0.2)));
    s.set_field("f_an_draft_limit", FieldValue::Angle(0.3));
    s.ok();
    match &s.cx.doc.feature(kept).unwrap().kind {
        crate::doc::FeatureKind::SurfaceCheck(x) => assert_eq!(x.limit, 0.3),
        other => panic!("{other:?}"),
    }
    // Not kept unless asked for.
    let count = s.cx.doc.state.features.len();
    assert!(s.run("gsd_connect_checker"));
    s.click(flat, false);
    s.ok();
    assert_eq!(s.cx.doc.state.features.len(), count);
}

/// A wall that leaves its neighbour like a wedge: the stretch out of reach is
/// told, limits count the joint, and they are kept with the analysis. A sheet
/// folded back is told too.
#[test]
fn joints_are_held_against_limits() {
    let mut s = Session::new();
    let line = |x: f64, y: f64| run_of_lines(&[v(0.0, 0.0), v(x, y)]);
    let first = wall(&mut s, "xy plane", &line(100.0, 0.0), 20.0);
    let second = wall(&mut s, "xy plane", &line(100.0, 0.3), 20.0);
    assert!(s.run("gsd_connect_checker"));
    s.click(first, false);
    s.click(second, false);
    let row = |s: &Session, key: &str| s.dialog_row(key).map(|f| f.value);
    let number = |s: &Session, key: &str| match row(s, key) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    };
    assert_eq!(row(&s, "f_an_failed"), None, "no limits asked for");
    s.set_field("f_an_max_gap", FieldValue::Length(0.2));
    // The walls stand beside each other: foot and top leave both the same way,
    // and so does the edge they begin at.
    assert_eq!(row(&s, "f_an_folded"), Some(FieldValue::Count(3)));
    assert_eq!(row(&s, "f_an_open"), Some(FieldValue::Count(2)));
    let sine = 0.3 / 100.0_f64.hypot(0.3);
    assert!((number(&s, "f_an_open_length") - 2.0 * (100.0 - 0.2 / sine)).abs() < 1e-5);
    assert!((number(&s, "f_an_open_width") - 100.0 * sine).abs() < 1e-9);
    s.set_field("f_an_limited", FieldValue::Bool(true));
    assert_eq!(row(&s, "f_an_failed"), Some(FieldValue::Count(3)));
    // Wide limits: only what is out of reach still fails.
    s.set_field("f_an_limit_distance", FieldValue::Length(1.0));
    s.set_field("f_an_limit_angle", FieldValue::Angle(4.0));
    s.set_field("f_an_limit_jump", FieldValue::Number(200.0));
    assert_eq!(row(&s, "f_an_failed"), Some(FieldValue::Count(2)));
    s.set_field("f_an_keep", FieldValue::Bool(true));
    let kept = ok(&mut s);
    round_trip(&mut s, kept);
    s.activate(kept);
    assert_eq!(row(&s, "f_an_limited"), Some(FieldValue::Bool(true)));
    let limit = Some(FieldValue::Length(1.0));
    assert_eq!(row(&s, "f_an_limit_distance"), limit);
    assert_eq!(row(&s, "f_an_failed"), Some(FieldValue::Count(2)));
}

/// The smallest radius is that of the surface or the curve, not that of a corner
/// of the display or of a tooth of the comb, and its place is marked.
#[test]
fn the_most_bent_places_are_marked() {
    let mut s = Session::new();
    let radius = |s: &Session| match s.dialog_row("f_an_min_radius").map(|f| f.value) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{other:?}"),
    };
    // An upright tube over an ellipse: b² / a at the ends of its long axis.
    let ellipse = SketchEntity::Ellipse {
        center: v(3.0, 1.0),
        major: v(20.0, 0.0),
        minor: 10.0,
        arc: None,
    };
    let tube = wall(&mut s, "xy plane", &[ellipse], 30.0);
    assert!(s.run("gsd_curvature_analysis"));
    s.click(tube, false);
    assert!((radius(&s) - 5.0).abs() < 1e-6, "{}", radius(&s));
    let at = s.overlay().points[0];
    assert!((at.y - 1.0).abs() < 1e-3);
    assert!(((at.x - 3.0).abs() - 20.0).abs() < 1e-3, "{at}");
    s.cancel();

    // A wave through four points: the number of teeth has no say.
    let points = [(0.0, 0.0), (10.0, 6.0), (25.0, -6.0), (40.0, 0.0)];
    let points = points.map(|(x, y)| point_at(&mut s, p3(x, y, 0.0)));
    assert!(s.run("gsd_spline"));
    for p in points {
        s.click(p, false);
    }
    let wave = ok(&mut s);
    assert!(s.run("gsd_curvature_analysis"));
    s.click(wave, false);
    let first = radius(&s);
    for teeth in [2, 7, 300] {
        s.set_field("f_an_comb_density", whole_number(teeth));
        assert_eq!(radius(&s), first);
    }
    let turns = s.dialog_row("f_an_turns").map(|f| f.value);
    assert!(matches!(turns, Some(FieldValue::Count(1..))), "{turns:?}");
    s.cancel();
}
