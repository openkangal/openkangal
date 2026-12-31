// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch Tools behaviour: value fields, Snap to Point, grid, sticky commands.

use crate::command::{FieldValue, LiveField};
use crate::session::Session;
use crate::sketch::{ConstraintKind, Element, Ref, Sketch, SketchEntity};
use glam::DVec2;
use std::f64::consts::{FRAC_PI_2, PI};

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A session editing a new sketch on the XY plane.
fn sketcher() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "xy plane")
            .unwrap()
            .id;
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
    s
}

fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn elements(s: &Session) -> Vec<&Element> {
    sketch(s).elements.iter().collect()
}

fn line(e: &Element) -> (DVec2, DVec2) {
    match e.curve {
        SketchEntity::Line { a, b } => (a, b),
        _ => panic!("not a line"),
    }
}

fn near(a: DVec2, b: DVec2) -> bool {
    a.distance(b) < 1e-9
}

fn field(s: &Session, key: &str) -> LiveField {
    s.live_fields()
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no live field {key}: {:?}", s.live_fields()))
}

fn value(s: &Session, key: &str) -> f64 {
    match field(s, key).value {
        FieldValue::Length(v) | FieldValue::Angle(v) => v,
        other => panic!("{other:?}"),
    }
}

fn lock(s: &mut Session, key: &str, v: f64) {
    let value = if key == "lf_angle" {
        FieldValue::Angle(v)
    } else {
        FieldValue::Length(v)
    };
    s.set_live(key, Some(value));
}

fn dimensions(s: &Session) -> Vec<ConstraintKind> {
    sketch(s)
        .constraints
        .iter()
        .map(|c| c.kind.clone())
        .filter(|k| k.value().is_some())
        .collect()
}

// ---- value fields -----------------------------------------------------------------

#[test]
fn live_values_follow_the_cursor() {
    let mut s = sketcher();
    assert!(s.live_fields().is_empty(), "no command, no fields");
    s.run("line");
    let keys: Vec<_> = s.live_fields().iter().map(|f| f.key).collect();
    assert_eq!(keys, ["lf_h", "lf_v"]);
    s.hover(v(12.5, 7.0), 0.0);
    assert_eq!(value(&s, "lf_h"), 12.5);
    assert_eq!(value(&s, "lf_v"), 7.0);
    assert!(!field(&s, "lf_h").locked);

    s.point(v(0.0, 0.0), 0.0);
    let keys: Vec<_> = s.live_fields().iter().map(|f| f.key).collect();
    assert_eq!(keys, ["lf_h", "lf_v", "lf_length", "lf_angle"]);
    s.hover(v(30.0, 40.0), 0.0);
    assert_eq!(value(&s, "lf_h"), 30.0);
    assert_eq!(value(&s, "lf_v"), 40.0);
    assert!((value(&s, "lf_length") - 50.0).abs() < 1e-9);
    assert!((value(&s, "lf_angle") - (4.0f64).atan2(3.0)).abs() < 1e-12);
    assert!(matches!(field(&s, "lf_angle").value, FieldValue::Angle(_)));
}

#[test]
fn a_locked_length_keeps_the_end_on_a_circle() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    lock(&mut s, "lf_length", 10.0);
    assert!(field(&s, "lf_length").locked);
    s.hover(v(30.0, 40.0), 0.0);
    let end = match s.rubber()[0] {
        SketchEntity::Line { b, .. } => b,
        _ => panic!(),
    };
    assert!(near(end, v(6.0, 8.0)), "{end}");
    assert!((value(&s, "lf_length") - 10.0).abs() < 1e-12);
    s.hover(v(-20.0, 0.0), 0.0);
    assert!((value(&s, "lf_h") + 10.0).abs() < 1e-9);
    assert!(
        s.active_id().is_some(),
        "a locked length alone does not finish"
    );
}

#[test]
fn a_locked_angle_keeps_the_end_on_a_ray() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(5.0, 5.0), 0.0);
    lock(&mut s, "lf_angle", FRAC_PI_2);
    s.hover(v(30.0, 40.0), 0.0);
    assert!((value(&s, "lf_h") - 5.0).abs() < 1e-9);
    assert!((value(&s, "lf_v") - 40.0).abs() < 1e-9);
    // Unlock again: the cursor rules.
    s.set_live("lf_angle", None);
    assert!(!field(&s, "lf_angle").locked);
    assert!((value(&s, "lf_h") - 30.0).abs() < 1e-9);
}

#[test]
fn a_line_from_a_typed_length_and_angle_is_exact_and_dimensioned() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(10.0, 10.0), 0.0);
    lock(&mut s, "lf_length", 20.0);
    assert!(s.active_id().is_some());
    lock(&mut s, "lf_angle", PI / 3.0);
    assert_eq!(s.active_id(), None, "length and angle fix the end point");
    let (a, b) = line(elements(&s)[0]);
    assert!(near(a, v(10.0, 10.0)));
    assert!(
        near(b, v(10.0 + 10.0, 10.0 + 20.0 * (PI / 3.0).sin())),
        "{b}"
    );
    let dims = dimensions(&s);
    assert_eq!(dims.len(), 2, "{dims:?}");
    assert!(dims
        .iter()
        .any(|k| matches!(k, ConstraintKind::Length { value, .. } if (value - 20.0).abs() < 1e-9)));
    assert!(dims.iter().any(|k| matches!(
        k,
        ConstraintKind::Angle { a, value, .. } if *a == Ref::H_AXIS && (value - PI / 3.0).abs() < 1e-9
    )));
    // The sketch stays solved with them: the line did not move.
    let (a2, b2) = line(elements(&s)[0]);
    assert!(near(a, a2) && near(b, b2));
}

#[test]
fn a_click_with_a_locked_length_creates_that_length() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    lock(&mut s, "lf_length", 10.0);
    s.point(v(30.0, 40.0), 0.0);
    assert_eq!(s.active_id(), None);
    let (_, b) = line(elements(&s)[0]);
    assert!(near(b, v(6.0, 8.0)));
    let dims = dimensions(&s);
    assert_eq!(dims.len(), 1);
    assert!(matches!(dims[0], ConstraintKind::Length { value, .. } if (value - 10.0).abs() < 1e-9));
}

#[test]
fn a_locked_length_survives_the_straightening_of_a_nearly_level_line() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    lock(&mut s, "lf_length", 10.0);
    s.point(v(40.0, 0.5), 1.0);
    let (a, b) = line(elements(&s)[0]);
    assert!(near(a, v(0.0, 0.0)) && near(b, v(10.0, 0.0)), "{b}");
    assert!(sketch(&s)
        .constraints
        .iter()
        .any(|c| matches!(c.kind, ConstraintKind::Horizontal { .. })));
    assert_eq!(dimensions(&s).len(), 1);
}

#[test]
fn typed_coordinates_make_points_but_no_dimensions() {
    let mut s = sketcher();
    s.run("line");
    lock(&mut s, "lf_h", 5.0);
    assert!(field(&s, "lf_h").locked);
    s.hover(v(50.0, 60.0), 0.0);
    assert_eq!(value(&s, "lf_h"), 5.0);
    assert_eq!(value(&s, "lf_v"), 60.0, "the other coordinate follows");
    lock(&mut s, "lf_v", 6.0);
    assert_eq!(s.live_fields().len(), 4, "the first point exists now");
    assert!(!field(&s, "lf_h").locked, "locks belong to one point");
    lock(&mut s, "lf_h", 15.0);
    lock(&mut s, "lf_v", 9.0);
    assert_eq!(s.active_id(), None);
    let (a, b) = line(elements(&s)[0]);
    assert!(near(a, v(5.0, 6.0)) && near(b, v(15.0, 9.0)));
    assert!(dimensions(&s).is_empty());
}

#[test]
fn a_typed_point_on_an_existing_point_is_coincident_with_it() {
    let mut s = sketcher();
    s.run("line");
    lock(&mut s, "lf_h", 0.0);
    lock(&mut s, "lf_v", 0.0);
    lock(&mut s, "lf_length", 10.0);
    lock(&mut s, "lf_angle", 0.0);
    assert_eq!(s.active_id(), None);
    assert!(sketch(&s).constraints.iter().any(|c| matches!(
        c.kind,
        ConstraintKind::Coincident { b, .. } if b == Ref::ORIGIN
    )));
}

#[test]
fn a_click_on_a_point_with_a_locked_coordinate_is_not_coincident() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    // Origin is a snap target; the locked V moves the point away from it.
    lock(&mut s, "lf_v", 5.0);
    s.point(v(0.0, 0.0), 1.0);
    let (_, b) = line(elements(&s)[0]);
    assert!(near(b, v(0.0, 5.0)));
    let coincident = sketch(&s)
        .constraints
        .iter()
        .filter(|c| matches!(c.kind, ConstraintKind::Coincident { .. }))
        .count();
    assert_eq!(coincident, 1, "only the start snapped");
}

#[test]
fn rectangle_fields_and_typed_sides() {
    let mut s = sketcher();
    s.run("rectangle");
    s.point(v(0.0, 0.0), 0.0);
    let keys: Vec<_> = s.live_fields().iter().map(|f| f.key).collect();
    assert_eq!(keys, ["lf_h", "lf_v", "lf_width", "lf_height"]);
    s.hover(v(-30.0, 20.0), 0.0);
    assert_eq!(value(&s, "lf_width"), 30.0);
    assert_eq!(value(&s, "lf_height"), 20.0);
    // Width locked: the second corner keeps that distance, on the cursor's side.
    lock(&mut s, "lf_width", 12.0);
    assert_eq!(s.active_id(), Some("rectangle"));
    s.hover(v(-30.0, 20.0), 0.0);
    assert_eq!(value(&s, "lf_h"), -12.0);
    assert_eq!(value(&s, "lf_v"), 20.0);
    lock(&mut s, "lf_height", 7.0);
    assert_eq!(s.active_id(), None, "width and height fix the corner");
    let xs: Vec<f64> = elements(&s)
        .iter()
        .flat_map(|e| [line(e).0.x, line(e).1.x])
        .collect();
    assert!(xs.iter().all(|x| *x == 0.0 || *x == -12.0), "{xs:?}");
    let ys: Vec<f64> = elements(&s)
        .iter()
        .flat_map(|e| [line(e).0.y, line(e).1.y])
        .collect();
    assert!(ys.iter().all(|y| *y == 0.0 || *y == 7.0), "{ys:?}");
    let dims = dimensions(&s);
    assert_eq!(dims.len(), 2);
    let mut lengths: Vec<f64> = dims.iter().filter_map(|k| k.value()).collect();
    lengths.sort_by(f64::total_cmp);
    assert_eq!(lengths, [7.0, 12.0]);
    // They are on a horizontal and a vertical side.
    let first = elements(&s)[0].id;
    let second = elements(&s)[1].id;
    assert!(dims.iter().any(|k| matches!(k, ConstraintKind::Length { line, value } if *line == Ref::curve(first) && *value == 12.0)));
    assert!(dims.iter().any(|k| matches!(k, ConstraintKind::Length { line, value } if *line == Ref::curve(second) && *value == 7.0)));
}

#[test]
fn a_rectangle_from_typed_corner_coordinates_has_no_dimensions() {
    let mut s = sketcher();
    s.run("rectangle");
    lock(&mut s, "lf_h", 1.0);
    lock(&mut s, "lf_v", 2.0);
    lock(&mut s, "lf_h", 11.0);
    lock(&mut s, "lf_v", 7.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(elements(&s).len(), 4);
    assert!(dimensions(&s).is_empty());
}

#[test]
fn circle_fields_and_typed_radius() {
    let mut s = sketcher();
    s.run("circle");
    lock(&mut s, "lf_h", 4.0);
    lock(&mut s, "lf_v", 3.0);
    let keys: Vec<_> = s.live_fields().iter().map(|f| f.key).collect();
    assert_eq!(keys, ["lf_h", "lf_v", "lf_radius", "lf_diameter"]);
    s.hover(v(4.0, 13.0), 0.0);
    assert_eq!(value(&s, "lf_radius"), 10.0);
    lock(&mut s, "lf_radius", 2.5);
    assert_eq!(s.active_id(), None, "the radius alone fixes the circle");
    match elements(&s)[0].curve {
        SketchEntity::Circle { center, radius } => {
            assert!(near(center, v(4.0, 3.0)));
            assert_eq!(radius, 2.5);
        }
        _ => panic!(),
    }
    let dims = dimensions(&s);
    assert!(matches!(dims[..], [ConstraintKind::Radius { value, .. }] if value == 2.5));
}

#[test]
fn a_circle_through_a_typed_point_has_no_radius_dimension() {
    let mut s = sketcher();
    s.run("circle");
    s.point(v(0.0, 0.0), 0.0);
    lock(&mut s, "lf_h", 3.0);
    assert_eq!(s.active_id(), Some("circle"));
    lock(&mut s, "lf_v", 4.0);
    assert_eq!(s.active_id(), None);
    match elements(&s)[0].curve {
        SketchEntity::Circle { radius, .. } => assert!((radius - 5.0).abs() < 1e-12),
        _ => panic!(),
    }
    assert!(dimensions(&s).is_empty());
}

#[test]
fn a_locked_length_and_coordinate_choose_the_nearer_of_two_points() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    lock(&mut s, "lf_length", 5.0);
    lock(&mut s, "lf_h", 3.0);
    s.hover(v(10.0, -20.0), 0.0);
    assert!((value(&s, "lf_v") + 4.0).abs() < 1e-9);
    s.hover(v(10.0, 20.0), 0.0);
    assert!((value(&s, "lf_v") - 4.0).abs() < 1e-9);
}

#[test]
fn a_newer_typed_value_overrules_the_locks_it_contradicts() {
    // A locked field always shows the value typed into it.
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    s.hover(v(30.0, 5.0), 0.0);
    s.set_live_held("lf_h", Some(FieldValue::Length(30.0)));
    s.set_live_held("lf_v", Some(FieldValue::Length(40.0)));
    assert!((value(&s, "lf_length") - 50.0).abs() < 1e-9);
    // An angle typed now: H (the oldest) goes; V and the angle fix the end.
    s.set_live_held("lf_angle", Some(FieldValue::Angle(FRAC_PI_2)));
    assert!(!field(&s, "lf_h").locked);
    assert!(field(&s, "lf_v").locked && field(&s, "lf_angle").locked);
    assert!((value(&s, "lf_angle") - FRAC_PI_2).abs() < 1e-12);
    assert!(value(&s, "lf_h").abs() < 1e-9);
    assert!((value(&s, "lf_length") - 40.0).abs() < 1e-9);
    assert!(elements(&s).is_empty(), "held values place nothing");
}

#[test]
fn invalid_typed_values_are_ignored() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    lock(&mut s, "lf_length", -3.0);
    lock(&mut s, "lf_length", 0.0);
    lock(&mut s, "lf_length", f64::NAN);
    assert!(!field(&s, "lf_length").locked);
    lock(&mut s, "lf_width", 3.0);
    assert!(s.live_fields().iter().all(|f| !f.locked), "unknown key");
}

#[test]
fn esc_clears_the_locks_and_the_command() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    lock(&mut s, "lf_length", 10.0);
    s.cancel();
    assert!(s.live_fields().is_empty());
    s.run("line");
    assert_eq!(s.live_fields().len(), 2);
    assert!(s.live_fields().iter().all(|f| !f.locked));
}

#[test]
fn typed_values_are_one_undo_step() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    lock(&mut s, "lf_length", 10.0);
    s.point(v(30.0, 40.0), 0.0);
    assert_eq!(elements(&s).len(), 1);
    s.run("undo");
    assert!(elements(&s).is_empty());
    assert!(sketch(&s).constraints.is_empty());
}

// ---- snap to point and grid ---------------------------------------------------------

#[test]
fn snap_to_point_snaps_to_the_grid_and_can_be_turned_off() {
    let mut s = sketcher();
    assert_eq!(s.checked("snap_to_point"), Some(true), "on by default");
    assert_eq!(s.checked("grid_display"), Some(true), "on by default");
    assert_eq!(s.cx.grid.step(), 10.0);
    s.run("line");
    s.hover(v(12.0, 18.0), 3.0);
    assert_eq!(value(&s, "lf_h"), 10.0);
    assert_eq!(value(&s, "lf_v"), 20.0);
    // Farther than the capture distance: free.
    s.hover(v(14.0, 15.0), 3.0);
    assert_eq!(value(&s, "lf_h"), 14.0);
    // Exact coordinates (tolerance 0) are never moved.
    s.hover(v(12.3, 18.7), 0.0);
    assert_eq!(value(&s, "lf_h"), 12.3);

    assert!(s.run("snap_to_point"), "a toggle does not end the tool");
    assert_eq!(s.active_id(), Some("line"));
    assert_eq!(s.checked("snap_to_point"), Some(false));
    s.hover(v(12.0, 18.0), 3.0);
    assert_eq!(value(&s, "lf_h"), 12.0);
    assert_eq!(s.snap(v(12.0, 18.0), 3.0), v(12.0, 18.0));
    s.run("snap_to_point");
    assert_eq!(s.snap(v(12.0, 18.0), 3.0), v(10.0, 20.0));
}

#[test]
fn existing_points_win_over_the_grid() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(13.0, 0.0), 0.0);
    s.point(v(13.0, 30.0), 0.0);
    // (12, 0): the grid point (10, 0) is at 2, the line end at 1.
    let (p, target) = s.snap_target(v(12.0, 0.0), 3.0);
    assert_eq!(p, v(13.0, 0.0));
    assert!(target.is_some());
    // Where no point is in range, the grid.
    let (p, target) = s.snap_target(v(21.0, 0.0), 3.0);
    assert_eq!(p, v(20.0, 0.0));
    assert!(target.is_none());
    // A drawn line starts coincident with the point it snapped to.
    s.run("line");
    s.point(v(12.0, 0.0), 3.0);
    s.point(v(40.0, 40.0), 3.0);
    assert!(sketch(&s)
        .constraints
        .iter()
        .any(|c| matches!(c.kind, ConstraintKind::Coincident { .. })));
}

#[test]
fn clicks_snap_to_the_grid_when_drawing() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(9.0, 1.0), 2.0);
    s.point(v(41.5, 38.5), 3.0);
    let (a, b) = line(elements(&s)[0]);
    assert!(near(a, v(10.0, 0.0)) && near(b, v(40.0, 40.0)), "{a} {b}");
}

#[test]
fn the_grid_options_dialog_sets_the_snap_step() {
    let mut s = sketcher();
    s.run("grid_options");
    assert_eq!(s.active_id(), Some("grid_options"));
    let fields = s.dialog().unwrap();
    assert_eq!(fields[0].value, FieldValue::Length(100.0));
    assert_eq!(
        fields[1].value,
        FieldValue::Integer {
            value: 10,
            min: 1,
            max: 100
        }
    );
    s.set_field("f_grid_primary", FieldValue::Length(50.0));
    s.set_field(
        "f_grid_graduations",
        FieldValue::Integer {
            value: 5,
            min: 1,
            max: 100,
        },
    );
    s.ok();
    assert_eq!(s.active_id(), None);
    assert_eq!(s.cx.grid.step(), 10.0);
    s.run("grid_options");
    s.set_field("f_grid_primary", FieldValue::Length(20.0));
    s.set_field(
        "f_grid_graduations",
        FieldValue::Integer {
            value: 4,
            min: 1,
            max: 100,
        },
    );
    s.ok();
    assert_eq!(s.cx.grid.step(), 5.0);
    // 7.4 is 2.4 from 5 but 2.6 from 10: the new step decides.
    assert_eq!(s.snap(v(7.4, 0.0), 3.0), v(5.0, 0.0));
    // Nonsense is refused and keeps the dialog open.
    s.run("grid_options");
    s.set_field(
        "f_grid_graduations",
        FieldValue::Integer {
            value: 0,
            min: 1,
            max: 100,
        },
    );
    s.ok();
    assert_eq!(s.error, Some("err_grid"));
    assert_eq!(s.active_id(), Some("grid_options"));
    s.set_field(
        "f_grid_graduations",
        FieldValue::Integer {
            value: 2,
            min: 1,
            max: 100,
        },
    );
    s.set_field("f_grid_primary", FieldValue::Length(-1.0));
    s.ok();
    assert_eq!(s.error, Some("err_grid"));
    s.cancel();
    assert_eq!(s.cx.grid.step(), 5.0);
}

#[test]
fn drawn_grid_lines_stay_readable_while_snapping_keeps_the_step() {
    let g = crate::command::GridSettings::default();
    assert_eq!(g.step(), 10.0);
    // Plenty of room: every 10 mm.
    assert_eq!(g.drawn_step(3.0), 10.0);
    assert_eq!(g.drawn_step(0.7), 10.0);
    // Denser than the minimum: only the primary lines.
    assert_eq!(g.drawn_step(0.5), 100.0);
    assert_eq!(g.drawn_step(0.05), 1000.0);
    // Snapping is unaffected by the zoom.
    assert_eq!(g.nearest(v(14.0, -26.0)), v(10.0, -30.0));
    let coarse = crate::command::GridSettings {
        graduations: 1,
        ..g
    };
    assert_eq!(coarse.drawn_step(0.01), 1000.0);
}

#[test]
fn grid_settings_belong_to_the_session_not_the_document() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(30.0, 0.0), 0.0);
    let text = s.cx.doc.to_json_at(None);
    let modified = s.cx.doc.is_modified();
    s.run("snap_to_point");
    s.run("grid_display");
    s.run("grid_options");
    s.set_field("f_grid_primary", FieldValue::Length(30.0));
    s.set_field(
        "f_grid_graduations",
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 100,
        },
    );
    s.ok();
    assert_eq!(s.cx.doc.to_json_at(None), text, "nothing of it is saved");
    assert_eq!(s.cx.doc.is_modified(), modified);
    let sketch_id = s.cx.active_sketch.unwrap();
    // Leave and enter the Sketcher again.
    s.run("exit_sketch");
    assert!(!s.enabled("grid_display"), "a Sketcher command");
    s.activate(sketch_id);
    assert_eq!(s.cx.workbench, crate::workbench::WorkbenchId::Sketcher);
    assert_eq!(s.checked("snap_to_point"), Some(false));
    assert_eq!(s.checked("grid_display"), Some(false));
    assert_eq!(s.cx.grid.step(), 10.0);
    // A fresh document keeps them too: they are the user's settings.
    s.run("new");
    assert_eq!(s.checked("snap_to_point"), Some(false));
    // And a document written now and opened has no trace of them.
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.grid, crate::command::GridSettings::default());
}

// ---- sticky commands ---------------------------------------------------------------

#[test]
fn a_sticky_line_repeats_until_esc() {
    let mut s = sketcher();
    assert_eq!(s.sticky(), None);
    assert!(s.run_sticky("line"));
    assert_eq!(s.sticky(), Some("line"));
    for i in 0..3 {
        let y = f64::from(i) * 20.0;
        s.point(v(0.0, y), 0.0);
        s.point(v(10.0, y), 0.0);
        assert_eq!(s.active_id(), Some("line"), "line {i} restarted");
        assert_eq!(s.sticky(), Some("line"));
    }
    assert_eq!(elements(&s).len(), 3);
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate the start point"
    );
    s.cancel();
    assert_eq!(s.active_id(), None);
    assert_eq!(s.sticky(), None);
    // Without sticky it ends after one use, as before.
    s.run("line");
    s.point(v(0.0, 100.0), 0.0);
    s.point(v(10.0, 100.0), 0.0);
    assert_eq!(s.active_id(), None);
}

#[test]
fn starting_another_command_ends_the_sticky_one() {
    let mut s = sketcher();
    s.run_sticky("line");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(10.0, 0.0), 0.0);
    assert_eq!(s.sticky(), Some("line"));
    assert!(s.run("circle"));
    assert_eq!(s.sticky(), None);
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(5.0, 0.0), 0.0);
    assert_eq!(s.active_id(), None, "the circle is not sticky");
    // Toggles and settings do not end it.
    s.run_sticky("rectangle");
    s.run("element_toggle");
    s.run("snap_to_point");
    assert_eq!(s.sticky(), Some("rectangle"));
    assert_eq!(s.active_id(), Some("rectangle"));
    // Another command can be made sticky instead.
    s.run_sticky("circle");
    assert_eq!(s.sticky(), Some("circle"));
}

#[test]
fn sticky_steps_undo_one_at_a_time() {
    let mut s = sketcher();
    s.run_sticky("line");
    for i in 0..2 {
        let y = f64::from(i) * 20.0;
        s.point(v(0.0, y), 0.0);
        s.point(v(10.0, y), 0.0);
    }
    assert_eq!(elements(&s).len(), 2);
    assert!(s.run("undo"));
    assert_eq!(elements(&s).len(), 1, "one line per undo step");
    assert_eq!(s.sticky(), None, "Undo is another command");
    assert!(s.run("undo"));
    assert!(elements(&s).is_empty());
}

#[test]
fn a_sticky_command_with_typed_values_repeats_too() {
    let mut s = sketcher();
    s.run_sticky("line");
    for y in [0.0, 30.0] {
        lock(&mut s, "lf_h", 0.0);
        lock(&mut s, "lf_v", y);
        lock(&mut s, "lf_length", 10.0);
        lock(&mut s, "lf_angle", 0.0);
        assert_eq!(s.active_id(), Some("line"));
        assert!(s.live_fields().iter().all(|f| !f.locked), "fresh locks");
    }
    assert_eq!(elements(&s).len(), 2);
}

#[test]
fn quick_constraint_from_a_selection_does_not_loop() {
    let mut s = sketcher();
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(10.0, 3.0), 0.0);
    s.run("line");
    s.point(v(20.0, 0.0), 0.0);
    s.point(v(30.0, 6.0), 0.0);
    let ids: Vec<_> = elements(&s).iter().map(|e| e.id).collect();
    let before = sketch(&s).constraints.len();
    // Selection -> command: two lines are constrained at once and their
    // dimension waits for the click that places it; the command then repeats
    // with nothing selected, so it does not loop.
    s.click_element(ids[0], false);
    s.click_element(ids[1], true);
    assert!(s.run_sticky("constraint"));
    assert_eq!(s.active_id(), Some("constraint"));
    assert_eq!(sketch(&s).constraints.len(), before + 1);
    s.point(v(15.0, -10.0), 0.0);
    assert_eq!(sketch(&s).constraints.len(), before + 1);
    assert_eq!(s.prompt(), "Select the element to constrain");
    assert!(s.cx.selection.is_empty());
    s.cancel();
    // Without a selection it waits for picks and repeats.
    assert!(s.run_sticky("constraint"));
    assert_eq!(s.sticky(), Some("constraint"));
    s.click_element(ids[0], false);
    s.click_element(ids[1], false);
    assert_eq!(s.active_id(), Some("constraint"), "restarted, empty");
    assert!(s.cx.selection.is_empty());
    assert_eq!(sketch(&s).constraints.len(), before + 2);
    s.cancel();
    assert_eq!(s.sticky(), None);
}

#[test]
fn sticky_ends_when_it_cannot_restart() {
    let mut s = Session::new();
    // In Part Design: Sketch picks a plane and enters the Sketcher, where it
    // cannot start again.
    assert!(s.run_sticky("sketch"));
    assert_eq!(s.sticky(), Some("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert_eq!(s.cx.workbench, crate::workbench::WorkbenchId::Sketcher);
    assert_eq!(s.sticky(), None);
    assert_eq!(s.active_id(), None);
    // Toggles and immediate commands are never sticky.
    assert!(s.run_sticky("snap_to_point"));
    assert!(s.run_sticky("fit_all"));
    assert_eq!(s.sticky(), None);
}

#[test]
fn a_sticky_dialog_command_reopens_after_ok() {
    let mut s = sketcher();
    s.run_sticky("grid_options");
    assert_eq!(s.sticky(), Some("grid_options"));
    s.ok();
    assert_eq!(s.active_id(), Some("grid_options"));
    s.cancel();
    assert_eq!(s.active_id(), None);
}
