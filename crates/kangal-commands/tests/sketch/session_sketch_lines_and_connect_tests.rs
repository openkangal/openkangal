// SPDX-License-Identifier: AGPL-3.0-or-later
//! The second Sketcher block, driven like a user: Infinite Line, Bisecting
//! Line, Centered Parallelogram, Keyhole Profile, Connect and Fix Together,
//! each on a sketch that pads into a part.

use crate::command::FieldValue;
use crate::constrain::Drag;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::{
    ConstraintKind, Element, ElementRole, Ref, Sketch, SketchEntity, INFINITE_HALF,
};
use glam::DVec2;
use kangal_solve::Status;
use std::f64::consts::{FRAC_PI_2, PI};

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

fn click(s: &mut Session, pts: &[(f64, f64)]) {
    for &(x, y) in pts {
        s.point(v(x, y), 0.0);
    }
}

fn line(s: &mut Session, a: (f64, f64), b: (f64, f64)) {
    assert!(s.run("line"));
    click(s, &[a, b]);
    assert_eq!(s.active_id(), None);
}

fn lock(s: &mut Session, key: &str, value: FieldValue) {
    s.set_live(key, Some(value));
}

fn solved(s: &Session) -> (Status, usize) {
    let solved = s.sketch_solved.as_ref().unwrap();
    (solved.status, solved.dof)
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    let FieldValue::Choice { options, .. } = s.tool_settings().unwrap().field(key).unwrap().value
    else {
        panic!("{key} is a choice");
    };
    s.set_field(key, FieldValue::Choice { options, selected });
}

/// Leaves the sketch and pads it; returns the pad's id.
fn pad(s: &mut Session, length: f64) -> FeatureId {
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let pad = s.cx.doc.state.features.last().unwrap().id;
    let shape = s.cx.build.shape(pad).expect("a solid");
    assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    pad
}

fn volume(s: &Session, pad: FeatureId) -> f64 {
    s.cx.build.shape(pad).unwrap().mesh.volume()
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1.0)
}

/// The direction of a line element.
fn direction(e: &Element) -> DVec2 {
    match e.curve {
        SketchEntity::Line { a, b } => (b - a).normalize(),
        ref other => panic!("not a line: {other:?}"),
    }
}

fn reopened(s: &Session) -> Session {
    let text = s.cx.doc.to_json_at(None);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    t
}

// ---- Infinite Line --------------------------------------------------------------

#[test]
fn an_infinite_centre_line_holds_a_cam_profile_and_stays_out_of_it() {
    let mut s = sketcher();
    // The cam: a circle of radius 20 off the origin.
    assert!(s.run("circle"));
    click(&mut s, &[(5.0, 3.0), (25.0, 3.0)]);
    let before = solved(&s).1;
    // A horizontal centre line through the cam's centre: the click on the
    // centre puts the line through it.
    assert!(s.run("line_infinite"));
    assert_eq!(s.prompt(), "Click a point the infinite line passes through");
    let circle = elements(&s)[0].id;
    s.point(v(5.0, 3.0), 0.5);
    assert_eq!(s.active_id(), None);
    let e = elements(&s);
    assert_eq!(e.len(), 2);
    assert!(e[1].infinite);
    assert!(e[1].points().is_empty(), "no end points");
    match e[1].curve {
        SketchEntity::Line { a, b } => {
            assert!((a.distance(b) - 2.0 * INFINITE_HALF).abs() < 1e-6);
            assert!((a.y - 3.0).abs() < 1e-9 && (b.y - 3.0).abs() < 1e-9);
        }
        ref other => panic!("{other:?}"),
    }
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        1
    );
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Coincident { a, .. } if *a == Ref::center(circle))
        ),
        1,
        "the line passes through the centre"
    );
    // Horizontal through the centre: nothing new is free.
    assert_eq!(solved(&s).1, before);

    // A slanted construction line through two points in empty space: two
    // freedoms (where it lies and how it turns), the tool keeps its mode.
    let before = solved(&s).1;
    assert!(s.run("line_infinite"));
    choose(&mut s, "il_kind", 2);
    assert_eq!(s.prompt(), "Click the first point of the infinite line");
    click(&mut s, &[(-50.0, -40.0), (-40.0, -30.0)]);
    let e = elements(&s);
    assert!(e[2].infinite);
    assert!(direction(&e[2]).dot(v(1.0, 1.0).normalize()).abs() > 1.0 - 1e-12);
    assert_eq!(solved(&s).1, before + 2);
    assert_eq!(s.cx.memory.infinite_line_kind, 2);

    // Dragging the slanted line (both its stored points, as the view does)
    // moves it across without stretching or turning it.
    let SketchEntity::Line { a: a0, b: b0 } = e[2].curve else {
        unreachable!()
    };
    let shift = v(-10.0, 10.0);
    assert!(s.drag_start());
    s.drag(&[
        Drag {
            point: Ref::start(e[2].id),
            to: a0 + shift,
        },
        Drag {
            point: Ref::end(e[2].id),
            to: b0 + shift,
        },
    ]);
    s.drag_end();
    let moved = &elements(&s)[2];
    match moved.curve {
        SketchEntity::Line { a, b } => {
            assert!((a.distance(b) - 2.0 * INFINITE_HALF).abs() < 1e-6);
            // (-60, -30) lies on the moved line.
            let d = (b - a).normalize();
            assert!((v(-60.0, -30.0) - a).perp_dot(d).abs() < 1e-6);
        }
        ref other => panic!("{other:?}"),
    }

    // Saved and opened again it is still infinite; undo takes it away.
    let t = reopened(&s);
    let sk =
        t.cx.doc
            .state
            .features
            .iter()
            .find_map(|f| match &f.kind {
                crate::doc::FeatureKind::Sketch(sk) => Some(sk.clone()),
                _ => None,
            })
            .unwrap();
    assert!(sk.elements[1].infinite && sk.elements[2].infinite);
    assert!(s.run("undo"));
    assert!(s.run("undo"));
    assert_eq!(elements(&s).len(), 2);
    assert!(s.run("redo"));
    assert_eq!(elements(&s).len(), 3);

    // The profile is the circle alone: the pad is a disc.
    let pad = pad(&mut s, 5.0);
    let exact = PI * 400.0 * 5.0;
    assert!(close(volume(&s, pad), exact, 2e-3), "{}", volume(&s, pad));
}

// ---- Bisecting Line -------------------------------------------------------------

#[test]
fn a_bisecting_line_halves_a_v_groove() {
    let mut s = sketcher();
    // The flanks of a V groove, 90 degrees apart, meeting at (0, 10).
    line(&mut s, (-20.0, 30.0), (0.0, 10.0));
    line(&mut s, (0.0, 10.0), (20.0, 30.0));
    assert!(s.run("line_bisecting"));
    assert_eq!(
        s.prompt(),
        "Click the first line, on the side of the angle to bisect"
    );
    s.point(v(-10.0, 20.0), 0.0);
    s.point(v(10.0, 20.0), 0.0);
    assert_eq!(s.active_id(), None);
    let e = elements(&s);
    assert_eq!(e.len(), 3);
    assert!(e[2].infinite);
    // The bisector of the groove is vertical, through its bottom.
    assert!(direction(&e[2]).dot(DVec2::Y).abs() > 1.0 - 1e-12);
    match e[2].curve {
        SketchEntity::Line { a, b } => assert!(a.x.abs() < 1e-9 && b.x.abs() < 1e-9),
        ref other => panic!("{other:?}"),
    }
}

// ---- Centered Parallelogram -----------------------------------------------------

#[test]
fn a_centered_parallelogram_gasket_pads() {
    let mut s = sketcher();
    // Two axes of a skewed flange through the origin: horizontal, and
    // through (0, 0) and (10, 20).
    assert!(s.run("line_infinite"));
    choose(&mut s, "il_kind", 0);
    click(&mut s, &[(0.0, 0.0)]);
    assert!(s.run("line_infinite"));
    choose(&mut s, "il_kind", 2);
    click(&mut s, &[(-5.0, -10.0), (5.0, 10.0)]);
    let n = elements(&s).len();
    assert!(s.run("parallelogram_centered"));
    assert_eq!(
        s.prompt(),
        "Click the first line the parallelogram is centred on"
    );
    s.point(v(30.0, 0.0), 0.0);
    s.point(v(2.5, 5.0), 0.0);
    assert_eq!(s.prompt(), "Click a corner of the parallelogram");
    s.hover(v(40.0, 20.0), 0.0);
    assert!(!s.rubber().is_empty());
    s.point(v(40.0, 20.0), 0.0);
    assert_eq!(s.active_id(), None);
    let e = elements(&s);
    assert_eq!(e.len(), n + 7, "4 sides, 2 diagonals, the centre");
    let standard: Vec<_> = e[n..]
        .iter()
        .filter(|e| e.role == ElementRole::Standard)
        .collect();
    assert_eq!(standard.len(), 4);
    // The sides run along the two lines.
    assert!(direction(standard[0]).dot(DVec2::X).abs() > 1.0 - 1e-9);
    assert!(direction(standard[1]).dot(v(1.0, 2.0).normalize()).abs() > 1.0 - 1e-9);
    // Two side lengths are left free.
    let (status, dof) = solved(&s);
    assert!(matches!(status, Status::Under | Status::Iso), "{status:?}");
    // A bolt hole in the middle.
    assert!(s.run("circle"));
    click(&mut s, &[(0.0, 0.0), (0.0, 5.0)]);
    assert!(solved(&s).1 >= dof.min(2));
    let pad = pad(&mut s, 3.0);
    // Corners (40, 20), (-20, 20), (-40, -20), (20, -20): area 2400.
    let exact = (2400.0 - 25.0 * PI) * 3.0;
    assert!(close(volume(&s, pad), exact, 2e-3), "{}", volume(&s, pad));
}

// ---- Keyhole Profile ------------------------------------------------------------

#[test]
fn a_keyhole_plate_pads() {
    let mut s = sketcher();
    // The keyhole: large arc radius 10 on the origin, small arc radius 4 at
    // (0, 30), all typed.
    assert!(s.run("keyhole_profile"));
    assert_eq!(s.prompt(), "Click the centre of the large arc");
    s.point(v(0.0, 0.0), 0.0);
    assert_eq!(s.prompt(), "Click the centre of the small arc");
    lock(&mut s, "lf_length", FieldValue::Length(30.0));
    lock(&mut s, "lf_angle", FieldValue::Angle(FRAC_PI_2));
    assert_eq!(
        s.prompt(),
        "Click a point on the small arc, or type its radius"
    );
    s.hover(v(3.0, 31.0), 0.0);
    lock(&mut s, "lf_radius", FieldValue::Length(4.0));
    // The prompt says whether the radius under the cursor makes a keyhole.
    s.hover(v(8.0, 3.0), 0.0);
    assert_eq!(
        s.prompt(),
        "Click a point on the large arc, or type its radius"
    );
    lock(&mut s, "lf_radius", FieldValue::Length(10.0));
    assert_eq!(s.active_id(), None);
    let e = elements(&s);
    assert_eq!(e.len(), 5, "2 lines, 2 arcs, the axis");
    assert_eq!(e[4].role, ElementRole::Construction);
    // Two tangencies at the small arc; the lines parallel to the axis and
    // the large arc's centre on it make the other two joints tangent.
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        2
    );
    let (status, _) = solved(&s);
    assert!(matches!(status, Status::Under | Status::Iso), "{status:?}");
    // The plate around it.
    assert!(s.run("rectangle"));
    click(&mut s, &[(-40.0, -30.0), (40.0, 50.0)]);
    let pad = pad(&mut s, 5.0);
    let (big, small, d) = (10.0f64, 4.0f64, 30.0f64);
    let h = (big * big - small * small).sqrt();
    let segment = big * big * (h / big).acos() - h * small;
    let keyhole = PI * big * big - segment + 2.0 * small * (d - h) + PI * small * small / 2.0;
    let exact = (80.0 * 80.0 - keyhole) * 5.0;
    assert!(close(volume(&s, pad), exact, 2e-3), "{}", volume(&s, pad));
}

#[test]
fn a_keyhole_whose_large_arc_reaches_the_small_one_is_refused() {
    let mut s = sketcher();
    assert!(s.run("keyhole_profile"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(0.0, 12.0), 0.0);
    s.point(v(4.0, 12.0), 0.0);
    // Radius 13 reaches past the small centre.
    s.hover(v(13.0, 0.0), 0.0);
    assert_eq!(
        s.prompt(),
        "The large arc reaches the small arc: move the centres apart or make the large arc smaller"
    );
    s.point(v(13.0, 0.0), 0.0);
    assert!(s.active_id().is_some(), "nothing is made");
    assert!(elements(&s).is_empty());
}

// ---- Connect --------------------------------------------------------------------

#[test]
fn connect_closes_a_lever_with_a_tangent_arc_and_a_spline() {
    let mut s = sketcher();
    // A lever outline with two gaps: at the lower right (40, 0) to
    // (60, 20), at the upper right (60, 40) to (50, 50).
    line(&mut s, (0.0, 0.0), (40.0, 0.0));
    line(&mut s, (60.0, 20.0), (60.0, 40.0));
    line(&mut s, (50.0, 50.0), (0.0, 50.0));
    line(&mut s, (0.0, 50.0), (0.0, 0.0));
    let ids: Vec<_> = elements(&s).iter().map(|e| e.id).collect();
    // An arc leaving the bottom line tangentially.
    assert!(s.run("sketch_connect"));
    assert_eq!(s.prompt(), "Click the first curve near the end to connect");
    s.point(v(35.0, 0.0), 0.0);
    assert_eq!(s.prompt(), "Click the second curve near the end to connect");
    s.point(v(60.0, 25.0), 0.0);
    assert_eq!(s.active_id(), None);
    let arc = elements(&s).last().unwrap().clone();
    match arc.curve {
        SketchEntity::Arc { center, start, end } => {
            assert!(center.distance(v(40.0, 20.0)) < 1e-6, "{center}");
            assert!(start.distance(v(40.0, 0.0)) < 1e-6 && end.distance(v(60.0, 20.0)) < 1e-6);
        }
        ref other => panic!("{other:?}"),
    }
    assert!(sketch(&s).constraints.iter().any(|c| matches!(
        c.kind,
        ConstraintKind::Tangent { a, b, .. } if a == Ref::curve(ids[0]) && b == Ref::curve(arc.id)
    )));
    // A tangent spline at the upper right.
    assert!(s.run("sketch_connect"));
    choose(&mut s, "connect_type", 1);
    s.point(v(60.0, 38.0), 0.0);
    s.point(v(48.0, 50.0), 0.0);
    assert_eq!(s.active_id(), None);
    let spline = elements(&s).last().unwrap().clone();
    match spline.curve {
        SketchEntity::Spline {
            ref points,
            start_tangent,
            end_tangent,
            ..
        } => {
            assert!(points[0].distance(v(60.0, 40.0)) < 1e-6);
            assert!(points[points.len() - 1].distance(v(50.0, 50.0)) < 1e-6);
            assert!(start_tangent.unwrap().distance(DVec2::Y) < 1e-9);
            assert!(end_tangent.unwrap().distance(-DVec2::X) < 1e-9);
        }
        ref other => panic!("{other:?}"),
    }
    let (status, _) = solved(&s);
    assert!(matches!(status, Status::Under | Status::Iso), "{status:?}");
    // One undo step each.
    assert!(s.run("undo"));
    assert_eq!(elements(&s).len(), 5);
    assert!(s.run("redo"));
    let pad = pad(&mut s, 4.0);
    let vol = volume(&s, pad);
    assert!(
        vol > 0.8 * 60.0 * 50.0 * 4.0 && vol < 60.0 * 50.0 * 4.0,
        "{vol}"
    );
}

/// The directions of two curves where their ends meet, one after the other.
fn is_smooth_at(s: &Session, a: Ref, b: Ref, within: f64) {
    let sk = sketch(s);
    let end = |r: Ref| {
        let e = sk.element(r.element().unwrap()).unwrap();
        let ends = crate::geom2::ends(&e.curve).unwrap();
        let at_start = r.part == crate::sketch::Part::Start;
        let p = if at_start { ends.0 } else { ends.1 };
        // Out of the curve through this end.
        let out = crate::geom2::travel_dir(&e.curve, at_start, true).unwrap();
        (p, out)
    };
    let ((p, out), (q, back)) = (end(a), end(b));
    assert!(p.distance(q) < within, "{p} {q}");
    assert!((out + back).length() < within, "{out} {back}");
}

#[test]
fn two_arcs_join_two_lines_smoothly() {
    let mut s = sketcher();
    // A step: two level lines, 20 apart in height, 40 between their ends.
    line(&mut s, (0.0, 0.0), (30.0, 0.0));
    line(&mut s, (70.0, 20.0), (100.0, 20.0));
    let lines: Vec<_> = elements(&s).iter().map(|e| e.id).collect();
    assert!(s.run("sketch_connect"));
    s.point(v(28.0, 0.0), 0.0);
    s.point(v(72.0, 20.0), 0.0);
    assert_eq!(s.active_id(), None);
    let made = elements(&s);
    assert_eq!(made.len(), 4, "two arcs");
    let (a, b) = (made[2].id, made[3].id);
    let smooth = |s: &Session, within: f64| {
        is_smooth_at(s, Ref::end(lines[0]), Ref::start(a), within);
        // The second arc turns right: stored against its travel.
        is_smooth_at(s, Ref::end(a), Ref::end(b), within);
        is_smooth_at(s, Ref::start(b), Ref::start(lines[1]), within);
    };
    smooth(&s, 1e-9);
    let arc = |s: &Session, id| match sketch(s).element(id).unwrap().curve {
        SketchEntity::Arc { center, start, .. } => center.distance(start),
        ref other => panic!("{other:?}"),
    };
    // Half the way each: 20 along and 10 up, radius (400 + 100) / 20.
    assert!((arc(&s, a) - 25.0).abs() < 1e-9 && (arc(&s, b) - 25.0).abs() < 1e-9);
    // Pulled, it stays smooth.
    assert!(s.drag_start());
    s.drag(&[Drag {
        point: Ref::start(lines[1]),
        to: v(80.0, 30.0),
    }]);
    s.drag_end();
    smooth(&s, 1e-6);
    assert!(s.run("undo") && s.run("undo"));
    assert_eq!(elements(&s).len(), 2, "one undo step");

    // One arc, a corner at its end.
    assert!(s.run("sketch_connect"));
    choose(&mut s, "connect_arc_ends", 1);
    s.point(v(28.0, 0.0), 0.0);
    s.point(v(72.0, 20.0), 0.0);
    assert_eq!(elements(&s).len(), 3);
}

#[test]
fn ends_in_one_line_get_no_arcs() {
    let mut s = sketcher();
    line(&mut s, (0.0, 0.0), (30.0, 0.0));
    line(&mut s, (70.0, 0.0), (100.0, 0.0));
    assert!(s.run("sketch_connect"));
    s.point(v(28.0, 0.0), 0.0);
    s.point(v(72.0, 0.0), 0.0);
    assert_eq!(s.error, Some("err_connect_arcs"));
    assert_eq!(s.active_id(), Some("sketch_connect"));
    assert_eq!(elements(&s).len(), 2);
}

// ---- Fix Together ---------------------------------------------------------------

#[test]
fn fix_together_moves_a_key_rigidly() {
    let mut s = sketcher();
    // A key: a triangle drawn freely, its corners joined.
    // (No side along H or V, so no Horizontal or Vertical holds its turn.)
    line(&mut s, (10.0, 10.0), (30.0, 14.0));
    line(&mut s, (30.0, 14.0), (18.0, 27.0));
    line(&mut s, (18.0, 27.0), (10.0, 10.0));
    let ids: Vec<_> = elements(&s).iter().map(|e| e.id).collect();
    let before = solved(&s).1;
    // An empty box does nothing.
    assert!(s.run("fix_together"));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::FixTogether { .. })),
        0
    );
    for (i, id) in ids.iter().enumerate() {
        s.click_element(*id, i > 0);
    }
    assert!(s.run("fix_together"));
    s.ok();
    assert_eq!(s.active_id(), None);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::FixTogether { .. })),
        1
    );
    // Three freedoms left: two of position, one of turn; the joints are held
    // by the set, nothing is redundant.
    let (status, dof) = solved(&s);
    assert_eq!((status, dof), (Status::Under, 3), "from {before}");
    // A drag of one corner carries the whole key without changing it.
    let side = |s: &Session, i: usize| match elements(s)[i].curve {
        SketchEntity::Line { a, b } => a.distance(b),
        ref other => panic!("{other:?}"),
    };
    let sides: Vec<f64> = (0..3).map(|i| side(&s, i)).collect();
    assert!(s.drag_start());
    s.drag(&[Drag {
        point: Ref::start(ids[0]),
        to: v(-5.0, 0.0),
    }]);
    s.drag_end();
    for (i, l) in sides.iter().enumerate() {
        assert!((side(&s, i) - l).abs() < 1e-6, "side {i}");
    }
    match elements(&s)[0].curve {
        SketchEntity::Line { a, .. } => assert!(a.distance(v(-5.0, 0.0)) < 1e-6, "{a}"),
        ref other => panic!("{other:?}"),
    }
    // Saved and opened again the set still holds.
    let t = reopened(&s);
    assert!(t.cx.doc.state.features.iter().any(|f| matches!(
        &f.kind,
        crate::doc::FeatureKind::Sketch(sk)
            if sk.constraints.iter().any(|c| matches!(c.kind, ConstraintKind::FixTogether { .. }))
    )));
    // Deleting the constraint frees the elements: back to the free triangle.
    assert!(s.run("undo"));
    assert!(s.run("undo"));
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::FixTogether { .. })),
        0
    );
    assert_eq!(solved(&s).1, before);
    assert!(s.run("redo"));
    assert!(s.run("redo"));
    let pad = pad(&mut s, 2.0);
    assert!(volume(&s, pad) > 0.0);
}

// ---- Value bar across a mode switch --------------------------------------

#[test]
fn typed_values_stay_when_the_mode_changes() {
    let mut s = sketcher();
    assert!(s.run("rectangle"));
    s.set_live_held("lf_h", Some(FieldValue::Length(12.0)));
    s.set_live_held("lf_v", Some(FieldValue::Length(-4.0)));
    assert!(elements(&s).is_empty(), "held values place nothing");
    assert!(s.switch_mode("rectangle_centered"));
    assert_eq!(s.active_id(), Some("rectangle_centered"));
    let held: Vec<_> = s
        .live_fields()
        .into_iter()
        .filter(|f| f.locked)
        .map(|f| (f.key, f.value))
        .collect();
    assert_eq!(
        held,
        [
            ("lf_h", FieldValue::Length(12.0)),
            ("lf_v", FieldValue::Length(-4.0))
        ]
    );
    assert!(elements(&s).is_empty(), "still nothing placed");
    // Enter places the centre from them.
    s.set_live("lf_v", Some(FieldValue::Length(-4.0)));
    s.point(v(22.0, 6.0), 0.0);
    let e = elements(&s);
    assert_eq!(
        e.iter().filter(|e| e.role == ElementRole::Standard).count(),
        4
    );
    let corners: Vec<DVec2> = e
        .iter()
        .filter_map(|e| match e.curve {
            SketchEntity::Line { a, .. } if e.role == ElementRole::Standard => Some(a),
            _ => None,
        })
        .collect();
    let centre = corners.iter().fold(DVec2::ZERO, |m, c| m + *c) / 4.0;
    assert!(centre.distance(v(12.0, -4.0)) < 1e-9, "{centre}");
}

// ---- Mirrored ellipse -----------------------------------------------------------

#[test]
fn a_mirrored_ellipse_keeps_its_original_size_in_a_plate() {
    let mut s = sketcher();
    let id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let e = sk.add(SketchEntity::Ellipse {
        center: v(20.0, 10.0),
        major: v(8.0, 3.0),
        minor: 4.0,
        arc: None,
    });
    let axis = sk.add(SketchEntity::Line {
        a: v(0.0, -20.0),
        b: v(0.0, 40.0),
    });
    sk.set_role(axis, ElementRole::Construction);
    s.click_element(e, false);
    assert!(s.run("mirror"));
    s.set_field(
        "f_axis",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_element(axis, false);
    s.ok();
    assert_eq!(s.error, None);
    let copy = elements(&s).last().unwrap().id;
    // One Symmetry of the whole curves holds place, turn and size
    // (symmetry.md).
    let ties: Vec<_> = sketch(&s)
        .constraints
        .iter()
        .filter(|c| c.kind.refs().contains(&Ref::curve(copy)))
        .collect();
    assert!(
        matches!(ties[..], [c] if matches!(c.kind, ConstraintKind::Symmetric { a, b, .. }
            if a == Ref::curve(e) && b == Ref::curve(copy))),
        "{ties:?}"
    );
    let solved = s.sketch_solved.as_ref().unwrap();
    assert!(solved.redundant.is_empty() && solved.conflicting.is_empty());
    // A new size of the original: the copy follows.
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    sk.constrain(ConstraintKind::SemiMajor {
        ellipse: Ref::curve(e),
        value: 10.0,
    });
    crate::constrain::solve(sk, &[]);
    match sketch(&s).element(copy).unwrap().curve {
        SketchEntity::Ellipse { major, minor, .. } => {
            assert!((major.length() - 10.0).abs() < 1e-6 && (minor - 4.0).abs() < 1e-6);
        }
        ref other => panic!("{other:?}"),
    }
    // The plate with the two elliptic cut-outs.
    assert!(s.run("rectangle"));
    click(&mut s, &[(-40.0, -20.0), (40.0, 40.0)]);
    let pad = pad(&mut s, 2.0);
    let exact = (80.0 * 60.0 - 2.0 * PI * 10.0 * 4.0) * 2.0;
    assert!(close(volume(&s, pad), exact, 2e-3), "{}", volume(&s, pad));
}
