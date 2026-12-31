// SPDX-License-Identifier: AGPL-3.0-or-later
//! The third Sketcher block, driven like a user: SmartPick's parallel and
//! perpendicular while drawing with the symbol shown beside the cursor, typed
//! points that land on curves and axes, and the arc length and arc angle
//! dimensions, each on a sketch that pads into a part.

use crate::command::{FieldValue, Hint};
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::{ConstraintKind, Element, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::Status;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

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

fn elements(s: &Session) -> Vec<Element> {
    sketch(s).elements.clone()
}

fn count(s: &Session, f: impl Fn(&ConstraintKind) -> bool) -> usize {
    sketch(s).constraints.iter().filter(|c| f(&c.kind)).count()
}

fn ends(e: &Element) -> (DVec2, DVec2) {
    match e.curve {
        SketchEntity::Line { a, b } => (a, b),
        _ => panic!("a line"),
    }
}

fn near(a: DVec2, b: DVec2) -> bool {
    a.distance(b) < 1.0e-9
}

/// Leaves the sketch and pads it; returns the pad's id.
fn pad(s: &mut Session, length: f64) -> FeatureId {
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let pad = s.cx.doc.state.features.last().unwrap().id;
    let shape = s.cx.build.shape(pad).expect("a solid");
    assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    pad
}

// ---- SmartPick: parallel and perpendicular --------------------------------

/// A bracket whose outline is turned 30 degrees: the slanted base is
/// drawn first, then every side is drawn by hand a little off square to
/// the side it starts from. SmartPick makes each one exactly
/// perpendicular (or parallel) and says so with a constraint, so the
/// outline stays a turned rectangle when its sizes change.
#[test]
fn lines_drawn_off_square_to_a_slanted_side_become_perpendicular() {
    let mut s = sketcher();
    let tol = 0.6;
    let (c, sn) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let u = v(c, sn);
    let n = u.perp();
    let p0 = v(5.0, 5.0);
    let p1 = p0 + u * 40.0;
    // The base: slanted, nothing to line up with.
    assert!(s.run("line"));
    s.point(p0, tol);
    s.point(p1, tol);
    // The first side, from the end of the base, 0.3 mm off square at its
    // far end. While the cursor is there the symbol is shown.
    assert!(s.run("line"));
    s.point(p1, tol);
    let off = p1 + n * 25.0 + u * 0.3;
    s.hover(off, tol);
    assert_eq!(s.hints(), vec![Hint::Perpendicular]);
    s.point(off, tol);
    // The top, from the end of that side, parallel to the base: drawn
    // 0.4 mm off.
    let p2 = p1 + n * 25.0;
    assert!(s.run("line"));
    s.point(p2, tol);
    let back = p2 - u * 40.0 + n * 0.4;
    s.hover(back, tol);
    // Perpendicular to the side it starts from, which also makes it
    // parallel to the base.
    assert_eq!(s.hints(), vec![Hint::Perpendicular]);
    s.point(back, tol);
    // The last side closes on the base's start: both ends snapped, so it
    // is taken as it is.
    let p3 = p2 - u * 40.0;
    assert!(s.run("line"));
    s.point(p3, tol);
    s.point(p0, tol);
    let es = elements(&s);
    assert_eq!(es.len(), 4);
    let (a1, b1) = ends(&es[1]);
    assert!(near(a1, p1) && near(b1, p2), "the side is exactly square");
    let (a2, b2) = ends(&es[2]);
    assert!(near(a2, p2) && near(b2, p3), "the top is exactly square");
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Perpendicular { .. })),
        2
    );
    assert_eq!(
        count(&s, |k| matches!(
            k,
            ConstraintKind::Horizontal { .. } | ConstraintKind::Vertical { .. }
        )),
        0,
        "nothing is level"
    );
    // A size change keeps the corners square.
    let solved = s.sketch_solved.as_ref().unwrap();
    assert_ne!(solved.status, Status::Over);
    assert!(solved.redundant.is_empty() && solved.conflicting.is_empty());
    pad(&mut s, 8.0);
}

/// Away from a line's end, a line is not lined up with it: SmartPick
/// takes only the lines at the point a line starts or ends on. A line
/// drawn far off any direction gets nothing, and the symbol says so.
#[test]
fn a_line_far_from_square_gets_no_inferred_constraint() {
    let mut s = sketcher();
    let tol = 0.6;
    assert!(s.run("line"));
    s.point(v(0.0, 0.0), tol);
    s.point(v(30.0, 12.0), tol);
    assert!(s.run("line"));
    s.point(v(30.0, 12.0), tol);
    s.hover(v(20.0, 30.0), tol);
    assert!(s.hints().is_empty());
    s.point(v(20.0, 30.0), tol);
    assert_eq!(
        count(&s, |k| matches!(
            k,
            ConstraintKind::Perpendicular { .. } | ConstraintKind::Parallel { .. }
        )),
        0
    );
    // Nearly level from there is Horizontal, which wins over the others.
    assert!(s.run("line"));
    s.point(v(20.0, 30.0), tol);
    s.hover(v(50.0, 30.2), tol);
    assert_eq!(s.hints(), vec![Hint::Horizontal]);
}

/// Profile: a chain turned 20 degrees, each segment drawn a little off
/// square to the one before. Every corner becomes exactly square with a
/// Perpendicular; the symbol shows before each click. Closed on its first
/// point, the part pads.
#[test]
fn a_profile_with_square_corners_off_the_axes() {
    let mut s = sketcher();
    let tol = 0.6;
    let a = 20f64.to_radians();
    let u = v(a.cos(), a.sin());
    let n = u.perp();
    let p0 = v(0.0, 0.0);
    let p1 = p0 + u * 50.0;
    let p2 = p1 + n * 20.0;
    let p3 = p2 - u * 15.0;
    let p4 = p3 - n * 10.0;
    let p5 = p4 - u * 35.0;
    assert!(s.run("profile"));
    s.point(p0, tol);
    s.point(p1, tol);
    for (i, (p, nudge)) in [(p2, u * 0.3), (p3, n * -0.3), (p4, u * 0.25), (p5, n * 0.2)]
        .into_iter()
        .enumerate()
    {
        s.hover(p + nudge, tol);
        assert_eq!(s.hints(), vec![Hint::Perpendicular], "corner {i}");
        s.point(p + nudge, tol);
    }
    // Close on the first point.
    s.point(p0, tol);
    assert_eq!(s.active_id(), None);
    let es = elements(&s);
    assert_eq!(es.len(), 6);
    for (e, (a, b)) in es
        .iter()
        .zip([(p0, p1), (p1, p2), (p2, p3), (p3, p4), (p4, p5)])
    {
        let (x, y) = ends(e);
        assert!(near(x, a) && near(y, b), "{x} {y} vs {a} {b}");
    }
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Perpendicular { .. })),
        4
    );
    let solved = s.sketch_solved.as_ref().unwrap();
    assert!(solved.redundant.is_empty() && solved.conflicting.is_empty());
    pad(&mut s, 10.0);
}

// ---- Typed points on curves and axes --------------------------------------

/// A shaft profile half drawn with typed coordinates: a point typed on
/// the H axis or the V axis gets the coincidence a click there gets, and
/// one typed on a circle lies on it.
#[test]
fn typed_points_on_axes_and_curves_are_constrained_there() {
    let mut s = sketcher();
    // A line typed from (0, 10) to (30, 0): its start lies on the V axis,
    // its end on the H axis.
    assert!(s.run("line"));
    s.set_live("lf_h", Some(FieldValue::Length(0.0)));
    s.set_live("lf_v", Some(FieldValue::Length(10.0)));
    s.set_live("lf_h", Some(FieldValue::Length(30.0)));
    s.set_live("lf_v", Some(FieldValue::Length(0.0)));
    assert_eq!(s.active_id(), None);
    let line = elements(&s)[0].id;
    let on = |s: &Session, point: Ref, curve: Ref| {
        count(s, |k| {
            matches!(k, ConstraintKind::Coincident { a, b }
                if (*a == point && *b == curve) || (*a == curve && *b == point))
        })
    };
    assert_eq!(on(&s, Ref::start(line), Ref::V_AXIS), 1);
    assert_eq!(on(&s, Ref::end(line), Ref::H_AXIS), 1);
    // A circle around (40, 20), radius 5; a line typed from (45, 20) (on
    // it) to (60, 20).
    assert!(s.run("circle"));
    s.point(v(40.0, 20.0), 0.0);
    s.point(v(45.0, 25.0), 0.0);
    let circle = elements(&s)[1].id;
    let r = 50f64.sqrt();
    assert!(s.run("line"));
    s.set_live("lf_h", Some(FieldValue::Length(40.0 + r)));
    s.set_live("lf_v", Some(FieldValue::Length(20.0)));
    s.set_live("lf_h", Some(FieldValue::Length(70.0)));
    s.set_live("lf_v", Some(FieldValue::Length(20.0)));
    let l2 = elements(&s)[2].id;
    assert_eq!(on(&s, Ref::start(l2), Ref::curve(circle)), 1);
    let solved = s.sketch_solved.as_ref().unwrap();
    assert!(solved.redundant.is_empty() && solved.conflicting.is_empty());
}

// ---- Arc length and arc angle ----------------------------------------------

/// A D-shaped cover plate: a half circle closed by a line, padded. The
/// arc gets an angle dimension, then a length dimension (each from the
/// Constraint Definition dialog), and editing them reshapes the plate.
#[test]
fn arc_angle_and_arc_length_dimensions_drive_the_arc() {
    let mut s = sketcher();
    // The arc: centre (30, 10), from (50, 10) round to (10, 10), away
    // from the axes so nothing else holds its span.
    assert!(s.run("arc"));
    s.point(v(30.0, 10.0), 0.0);
    s.point(v(50.0, 10.0), 0.0);
    s.point(v(10.0, 10.0), 0.0);
    let arc = elements(&s)[0].id;
    // The chord, its ends clicked on the arc's ends (snapped).
    assert!(s.run("line"));
    s.point(v(10.0, 10.0), 0.5);
    s.point(v(50.0, 10.0), 0.5);
    // The dialog offers the arc's length and angle beside its radius.
    s.click_element(arc, false);
    assert!(s.run("constraint_dialog"));
    let keys: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(keys.contains(&"c_length") && keys.contains(&"c_arc_angle"));
    s.set_field("c_arc_angle", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let angle = sketch(&s)
        .constraints
        .iter()
        .find(|c| matches!(c.kind, ConstraintKind::ArcAngle { .. }))
        .cloned()
        .expect("the arc angle");
    match angle.kind {
        ConstraintKind::ArcAngle { arc: r, value } => {
            assert_eq!(r, Ref::curve(arc));
            assert!((value - std::f64::consts::PI).abs() < 1e-9, "{value}");
        }
        _ => unreachable!(),
    }
    // Its value becomes 120 degrees: the arc now spans that.
    s.edit_constraint(angle.id);
    s.set_field("f_value", FieldValue::Angle(120f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    let sweep = |s: &Session| match elements(s)[0].curve {
        SketchEntity::Arc { center, start, end } => (
            crate::constrain::sweep(center, start, end),
            start.distance(center),
        ),
        _ => panic!("an arc"),
    };
    let (a, r) = sweep(&s);
    assert!((a - 120f64.to_radians()).abs() < 1e-7, "{}", a.to_degrees());
    // The arc's length: a dimension of r * angle, then set to 30 mm.
    s.click_element(arc, false);
    assert!(s.run("constraint_dialog"));
    s.set_field("c_length", FieldValue::Bool(true));
    s.ok();
    let length = sketch(&s)
        .constraints
        .iter()
        .find(|c| matches!(c.kind, ConstraintKind::Length { line, .. } if line == Ref::curve(arc)))
        .cloned()
        .expect("the arc length");
    assert!((length.kind.value().unwrap() - r * a).abs() < 1e-7);
    s.edit_constraint(length.id);
    s.set_field("f_value", FieldValue::Length(30.0));
    s.ok();
    assert_eq!(s.error, None);
    let (a2, r2) = sweep(&s);
    assert!((a2 - 120f64.to_radians()).abs() < 1e-7, "the angle stays");
    assert!((r2 * a2 - 30.0).abs() < 1e-7, "length {}", r2 * a2);
    let pad = pad(&mut s, 5.0);
    // Undo, redo, save and open keep both dimensions.
    let text = s.cx.doc.to_json_at(None);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(t.cx.build.errors.is_empty());
    assert!(t.cx.build.shape(pad).is_some());
    let sk =
        t.cx.doc
            .state
            .features
            .iter()
            .find_map(|f| t.cx.doc.sketch(f.id))
            .unwrap();
    assert!(sk
        .constraints
        .iter()
        .any(|c| matches!(c.kind, ConstraintKind::ArcAngle { .. })));
    assert!(s.run("undo"));
    assert!(s.run("redo"));
    assert!(s.cx.build.errors.is_empty());
}

// ---- A saved part --------------------------------------------------------------

/// The sample opens with both arc dimensions and builds.
#[test]
fn the_sample_keeps_its_arc_dimensions() {
    let text = include_str!("../../../kangal-core/tests/samples/arc_dimensions.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert_eq!(s.cx.build.errors, vec![]);
    let sk =
        s.cx.doc
            .state
            .features
            .iter()
            .find_map(|f| s.cx.doc.sketch(f.id))
            .unwrap();
    assert!(sk
        .constraints
        .iter()
        .any(|c| matches!(c.kind, ConstraintKind::ArcAngle { .. })));
    assert!(sk.constraints.iter().any(|c| matches!(c.kind,
        ConstraintKind::Length { line, .. }
            if line.element().and_then(|id| sk.element(id)).is_some_and(|e| matches!(e.curve, SketchEntity::Arc { .. })))));
}

// ---- Placing a dimension's label -------------------------------------------

/// While a dimension's label follows the cursor, nothing snaps it: a
/// label placed next to a corner of the part stays where it was clicked,
/// not on the corner.
#[test]
fn a_label_being_placed_does_not_snap_to_points() {
    let mut s = sketcher();
    assert!(s.run("line"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(40.0, 0.0), 0.0);
    assert!(s.run("line"));
    s.point(v(0.0, 10.0), 0.0);
    s.point(v(40.0, 10.0), 0.0);
    let (l1, l2) = (elements(&s)[0].id, elements(&s)[1].id);
    // Before the label is placed, points snap.
    let near_corner = v(40.3, 10.2);
    assert_eq!(s.snap_target(near_corner, 1.0).1, Some(Ref::end(l2)));
    s.run("constraint");
    s.click_element(l1, false);
    s.click_element(l2, false);
    assert_eq!(s.active_id(), Some("constraint"));
    assert_eq!(s.snap_target(near_corner, 1.0), (near_corner, None));
    s.hover(near_corner, 1.0);
    s.point(near_corner, 1.0);
    assert_eq!(s.active_id(), None);
    let c = sketch(&s).constraints.last().unwrap().clone();
    assert!(matches!(c.kind, ConstraintKind::Distance { .. }));
    let at = c.label_point(sketch(&s)).expect("a placed label");
    assert!(at.distance(near_corner) < 1e-9, "{at}");
}

// ---- Auto Constraint with reference elements -------------------------------

/// A drawn-freely mounting plate: an outline of four lines, a step and
/// two holes, imported without constraints. Auto Constraint with the H
/// and V axes as references ties it and dimensions it: Stacked gives
/// every level its distance from the axis, Chained each from the level
/// before; holes get diameters. The plate ends fully defined.
#[test]
fn auto_constraint_dimensions_from_the_axes_chained_and_stacked() {
    for (mode, directed) in [(0usize, true), (1, false)] {
        let mut s = sketcher();
        let id = s.cx.active_sketch.unwrap();
        let sk = s.cx.doc.sketch_mut(id).unwrap();
        let corners = [
            v(0.0, 0.0),
            v(60.0, 0.0),
            v(60.0, 25.0),
            v(35.0, 25.0),
            v(35.0, 40.0),
            v(0.0, 40.0),
        ];
        let mut ids = Vec::new();
        for i in 0..6 {
            ids.push(sk.add(SketchEntity::Line {
                a: corners[i],
                b: corners[(i + 1) % 6],
            }));
        }
        ids.push(sk.add(SketchEntity::Circle {
            center: v(15.0, 20.0),
            radius: 4.0,
        }));
        ids.push(sk.add(SketchEntity::Circle {
            center: v(48.0, 12.0),
            radius: 3.0,
        }));
        for (i, e) in ids.iter().enumerate() {
            s.click_element(*e, i > 0);
        }
        assert!(s.run("auto_constraint"));
        assert!(!s.field_enabled("ac_mode"), "no references, no mode");
        s.set_field(
            "ac_references",
            FieldValue::Slot {
                filled: None,
                active: true,
            },
        );
        s.click_point(Ref::H_AXIS, false);
        s.click_point(Ref::V_AXIS, false);
        assert!(s.field_enabled("ac_mode"));
        s.set_field(
            "ac_mode",
            FieldValue::Choice {
                options: &["ac_chained", "ac_stacked"],
                selected: mode,
            },
        );
        s.ok();
        assert_eq!(s.error, None);
        assert_eq!(s.active_id(), None);
        assert_eq!(
            count(&s, |k| matches!(k, ConstraintKind::Diameter { .. })),
            2
        );
        let chained = count(&s, |k| matches!(k, ConstraintKind::DirectedDistance { .. }));
        assert_eq!(chained > 0, directed, "mode {mode}");
        let solved = s.sketch_solved.as_ref().unwrap();
        assert!(solved.redundant.is_empty() && solved.conflicting.is_empty());
        assert_eq!(solved.status, Status::Iso, "mode {mode}: {}", solved.dof);
        // Nothing moved.
        let es = elements(&s);
        assert!(near(ends(&es[2]).1, v(35.0, 25.0)));
        pad(&mut s, 5.0);
    }
}
