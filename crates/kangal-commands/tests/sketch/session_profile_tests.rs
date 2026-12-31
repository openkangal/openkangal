// SPDX-License-Identifier: AGPL-3.0-or-later
//! Profile toolbar behaviour: arcs, Profile, Three Point Circle, the
//! rectangles, Elongated Hole, Point, Axis, Polygon, driven like a user.

use crate::command::FieldValue;
use crate::constrain::ElementStatus;
use crate::doc::FeatureId;
use crate::naming::{Role, SubRef};
use crate::session::Session;
use crate::sketch::{ConstraintKind, Element, ElementRole, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_kernel::profile::arc_sweep;
use kangal_solve::Status;
use std::f64::consts::{FRAC_PI_2, PI};

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn sketcher() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
    s
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn elements(s: &Session) -> Vec<Element> {
    sketch(s).elements.clone()
}

fn kinds(s: &Session) -> Vec<ConstraintKind> {
    sketch(s)
        .constraints
        .iter()
        .map(|c| c.kind.clone())
        .collect()
}

fn count(s: &Session, f: impl Fn(&ConstraintKind) -> bool) -> usize {
    kinds(s).iter().filter(|k| f(k)).count()
}

fn near(a: DVec2, b: DVec2) -> bool {
    a.distance(b) < 1e-9
}

/// (centre, start, end, radius, sweep) of an arc element.
fn arc(e: &Element) -> (DVec2, DVec2, DVec2, f64, f64) {
    match e.curve.clone() {
        SketchEntity::Arc { center, start, end } => (
            center,
            start,
            end,
            start.distance(center),
            arc_sweep(center, start, end),
        ),
        other => panic!("not an arc: {other:?}"),
    }
}

fn click(s: &mut Session, pts: &[(f64, f64)]) {
    for &(x, y) in pts {
        s.point(v(x, y), 0.0);
    }
}

fn lock(s: &mut Session, key: &str, value: FieldValue) {
    s.set_live(key, Some(value));
}

fn solved(s: &Session) -> (Status, usize) {
    let solved = s.sketch_solved.as_ref().unwrap();
    (solved.status, solved.dof)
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

// ---- arcs -----------------------------------------------------------------------

#[test]
fn a_three_point_arc_goes_through_its_clicks() {
    let mut s = sketcher();
    assert!(s.run("arc_3pt"));
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate the start point of the arc"
    );
    s.point(v(10.0, 0.0), 0.0);
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate a point on the arc"
    );
    s.hover(v(0.0, 10.0), 0.0);
    assert_eq!(s.rubber().len(), 1, "a guide line");
    s.point(v(0.0, 10.0), 0.0);
    s.hover(v(-10.0, 0.0), 0.0);
    assert!(matches!(s.rubber()[..], [SketchEntity::Arc { .. }]));
    s.point(v(-10.0, 0.0), 0.0);
    assert_eq!(s.active_id(), None);
    let e = elements(&s);
    assert_eq!(e.len(), 1);
    let (c, a, b, r, sweep) = arc(&e[0]);
    assert!(near(c, DVec2::ZERO) && (r - 10.0).abs() < 1e-9);
    assert!(near(a, v(10.0, 0.0)) && near(b, v(-10.0, 0.0)));
    assert!((sweep - PI).abs() < 1e-9);
    // Both ends were clicked on the H axis and lie on it.
    for end in [Ref::start(e[0].id), Ref::end(e[0].id)] {
        assert!(kinds(&s).contains(&ConstraintKind::Coincident {
            a: end,
            b: Ref::H_AXIS
        }));
    }
    assert_eq!(solved(&s), (Status::Under, 3));
    // One undo step.
    s.run("undo");
    assert!(elements(&s).is_empty());

    // Through the bottom: the counter-clockwise arc starts at the last click.
    s.run("arc_3pt");
    click(&mut s, &[(10.0, 0.0), (0.0, -10.0), (-10.0, 0.0)]);
    let (_, a, _, _, _) = arc(&elements(&s)[0]);
    assert!(near(a, v(-10.0, 0.0)));
    // Three points in line make nothing; the tool keeps waiting.
    s.run("arc_3pt");
    click(&mut s, &[(0.0, 50.0), (5.0, 50.0), (10.0, 50.0)]);
    assert_eq!(s.active_id(), Some("arc_3pt"));
    assert_eq!(elements(&s).len(), 1);
    s.cancel();
}

#[test]
fn arcs_are_coincident_with_the_points_they_snap_to() {
    let mut s = sketcher();
    s.run("line");
    click(&mut s, &[(0.0, 0.0), (20.0, 0.0)]);
    let l = elements(&s)[0].id;
    // Starting with limits: start on the line end, end free, then a point
    // above; the counter-clockwise arc runs from the end click.
    s.run("arc_3pt_limits");
    s.point(v(20.2, 0.1), 0.5);
    s.point(v(40.0, 0.0), 0.0);
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate a point on the arc"
    );
    s.point(v(30.0, -10.0), 0.0);
    let e = elements(&s);
    let (c, a, b, _, _) = arc(&e[1]);
    assert!(near(c, v(30.0, 0.0)), "{c}");
    assert!(near(a, v(20.0, 0.0)) && near(b, v(40.0, 0.0)));
    let joint = kinds(&s).into_iter().find_map(|k| match k {
        ConstraintKind::Coincident { a, b } if b == Ref::end(l) => Some(a),
        _ => None,
    });
    assert_eq!(joint, Some(Ref::start(e[1].id)));
    assert_eq!(
        sketch(&s).point(&joint.unwrap()),
        Some(v(20.0, 0.0)),
        "the reference is the arc end that lies there"
    );
    // A point snapped on the way of a three point arc lies on its curve.
    s.run("arc_3pt");
    s.point(v(0.0, 30.0), 0.0);
    s.point(v(0.1, 0.1), 0.5);
    s.point(v(-30.0, 0.0), 0.0);
    let last = elements(&s).last().unwrap().id;
    assert!(kinds(&s).contains(&ConstraintKind::Coincident {
        a: Ref::curve(last),
        b: Ref::ORIGIN
    }));
    assert_ne!(solved(&s).0, Status::Inconsistent);
}

#[test]
fn an_arc_from_its_centre_runs_the_way_the_cursor_turned() {
    let mut s = sketcher();
    s.run("arc");
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate the arc center"
    );
    s.point(v(0.0, 0.0), 0.0);
    let keys: Vec<_> = s.live_fields().iter().map(|f| f.key).collect();
    assert_eq!(keys, ["lf_h", "lf_v", "lf_radius", "lf_angle"]);
    s.point(v(10.0, 0.0), 0.0);
    let keys: Vec<_> = s.live_fields().iter().map(|f| f.key).collect();
    assert_eq!(keys, ["lf_h", "lf_v", "lf_sweep"]);
    // Clockwise round to the bottom.
    for k in 1..=9 {
        let a = -(k as f64) * 10.0f64.to_radians();
        s.hover(v(20.0 * a.cos(), 20.0 * a.sin()), 0.0);
    }
    let sweep = s
        .live_fields()
        .iter()
        .find(|f| f.key == "lf_sweep")
        .unwrap()
        .value;
    assert!(matches!(sweep, FieldValue::Angle(a) if (a + FRAC_PI_2).abs() < 1e-9));
    s.point(v(0.0, -20.0), 0.0);
    let (c, a, b, r, sw) = arc(&elements(&s)[0]);
    assert!(near(c, DVec2::ZERO) && (r - 10.0).abs() < 1e-9);
    assert!(near(a, v(0.0, -10.0)), "the end is on the circle: {a}");
    assert!(near(b, v(10.0, 0.0)) && (sw - FRAC_PI_2).abs() < 1e-9);

    // Counter-clockwise, three quarters of a turn, without hovering: the
    // clicks alone take the shorter way, typed values the given one.
    s.run("arc");
    s.point(v(50.0, 0.0), 0.0);
    lock(&mut s, "lf_radius", FieldValue::Length(5.0));
    lock(&mut s, "lf_angle", FieldValue::Angle(0.0));
    lock(&mut s, "lf_sweep", FieldValue::Angle(1.5 * PI));
    assert_eq!(s.active_id(), None, "the typed values define the arc");
    let e = elements(&s);
    let (c, a, b, r, sw) = arc(&e[1]);
    assert!(near(c, v(50.0, 0.0)) && near(a, v(55.0, 0.0)) && (r - 5.0).abs() < 1e-9);
    assert!(near(b, v(50.0, -5.0)) && (sw - 1.5 * PI).abs() < 1e-9);
    assert!(kinds(&s).contains(&ConstraintKind::Radius {
        circle: Ref::curve(e[1].id),
        value: 5.0
    }));
}

#[test]
fn a_three_point_circle_lies_on_its_points() {
    let mut s = sketcher();
    s.run("circle_3pt");
    s.point(v(0.1, -0.1), 0.5);
    s.point(v(20.0, 0.0), 0.0);
    s.point(v(10.0, 10.0), 0.0);
    let e = elements(&s);
    match e[0].curve.clone() {
        SketchEntity::Circle { center, radius } => {
            assert!(near(center, v(10.0, 0.0)) && (radius - 10.0).abs() < 1e-9);
        }
        other => panic!("{other:?}"),
    }
    assert!(kinds(&s).contains(&ConstraintKind::Coincident {
        a: Ref::curve(e[0].id),
        b: Ref::ORIGIN
    }));
    assert_eq!(
        solved(&s),
        (Status::Under, 2),
        "the circle turns about the origin"
    );
}

// ---- points, axis ---------------------------------------------------------------

#[test]
fn points_are_sketch_elements_that_constraints_can_use() {
    let mut s = sketcher();
    assert!(s.run_sticky("point"));
    s.point(v(0.2, 0.0), 0.5);
    s.point(v(15.0, 5.0), 0.0);
    assert_eq!(s.active_id(), Some("point"), "sticky");
    s.cancel();
    let e = elements(&s);
    assert_eq!(e.len(), 2);
    assert!(matches!(e[0].curve, SketchEntity::Point { p } if p == DVec2::ZERO));
    assert!(kinds(&s).contains(&ConstraintKind::Coincident {
        a: Ref::start(e[0].id),
        b: Ref::ORIGIN
    }));
    // Points are no profile.
    let summary = crate::commands::summarize(sketch(&s));
    assert_eq!((summary.closed_profiles, summary.open_ends), (0, 0));
    // Selected as an element, a point offers Fix in the dialog (it is a point).
    s.click_element(e[1].id, false);
    s.run("constraint_dialog");
    let rows: Vec<_> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(rows.contains(&"c_fix"), "{rows:?}");
    s.set_field("c_fix", FieldValue::Bool(true));
    s.ok();
    assert_eq!(
        s.sketch_solved.as_ref().unwrap().element(e[1].id),
        Some(ElementStatus::Iso)
    );
    // The quick dimension between two points is their distance.
    s.run("constraint");
    s.click_point(Ref::start(e[0].id), false);
    s.click_point(Ref::start(e[1].id), false);
    let value = kinds(&s).iter().find_map(|k| match k {
        ConstraintKind::Distance { value, .. } => Some(*value),
        _ => None,
    });
    assert!((value.unwrap() - 250.0f64.sqrt()).abs() < 1e-9);
}

#[test]
fn the_axis_tool_draws_the_sketch_axis() {
    let mut s = sketcher();
    s.run("axis");
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate the start point of the axis"
    );
    // Beside the V axis: one drawn on it lies on it instead.
    click(&mut s, &[(-5.0, -10.0), (-5.0, 10.0)]);
    s.run("axis");
    click(&mut s, &[(5.0, -10.0), (5.0, 10.0)]);
    let e = elements(&s);
    assert_eq!(e[1].role, ElementRole::Axis);
    assert_eq!(e[0].role, ElementRole::Construction, "one axis per sketch");
    // SmartPick made it vertical.
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Vertical { .. })),
        2
    );
}

// ---- rectangles, hole, hexagon --------------------------------------------------

#[test]
fn a_centered_rectangle_keeps_its_centre_and_pads() {
    let mut s = sketcher();
    s.run("rectangle_centered");
    s.point(v(0.1, 0.1), 0.5);
    lock(&mut s, "lf_width", FieldValue::Length(40.0));
    lock(&mut s, "lf_height", FieldValue::Length(20.0));
    assert_eq!(s.active_id(), None);
    let e = elements(&s);
    assert_eq!(e.len(), 5, "4 sides and the centre point");
    assert_eq!(e[4].role, ElementRole::Construction);
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Length { .. })), 2);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Equidistant { .. })),
        2
    );
    assert_eq!(
        solved(&s),
        (Status::Iso, 0),
        "centre on the origin, typed sides"
    );
    let pad = pad(&mut s, 10.0);
    assert!((volume(&s, pad) - 8000.0).abs() < 1e-6);
}

#[test]
fn an_oriented_rectangle_stays_a_rectangle() {
    let mut s = sketcher();
    s.run("rectangle_oriented");
    click(&mut s, &[(0.0, 0.0), (30.0, 40.0)]);
    let keys: Vec<_> = s.live_fields().iter().map(|f| f.key).collect();
    assert_eq!(keys, ["lf_h", "lf_v", "lf_height"]);
    s.hover(v(-8.0, 6.0), 0.0);
    assert_eq!(s.rubber().len(), 4);
    lock(&mut s, "lf_height", FieldValue::Length(10.0));
    assert_eq!(s.active_id(), None);
    let e = elements(&s);
    assert_eq!(e.len(), 4);
    match e[2].curve {
        SketchEntity::Line { a, .. } => assert!(near(a, v(22.0, 46.0)), "{a}"),
        _ => unreachable!(),
    }
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Parallel { .. })),
        2
    );
    // The first corner is on the origin (an exact click on it), the height
    // typed: the direction and length of the first side remain.
    assert_eq!(solved(&s), (Status::Under, 2));
    // Dragging a corner keeps right angles.
    s.drag_start();
    s.drag(&[crate::constrain::Drag {
        point: Ref::end(e[1].id),
        to: v(30.0, 60.0),
    }]);
    s.drag_end();
    let e = elements(&s);
    let dir = |e: &Element| match e.curve {
        SketchEntity::Line { a, b } => b - a,
        _ => unreachable!(),
    };
    assert!(dir(&e[0]).dot(dir(&e[1])).abs() < 1e-6);
    let pad = pad(&mut s, 2.0);
    assert!(volume(&s, pad) > 0.0);
}

/// An elongated hole with centres (0, 0) and (30, 0), radius 5 typed.
fn elongated_hole(s: &mut Session) {
    s.run("elongated_hole");
    s.point(v(0.0, 0.0), 0.0);
    lock(s, "lf_length", FieldValue::Length(30.0));
    lock(s, "lf_angle", FieldValue::Angle(0.0));
    assert_eq!(s.prompt(), "Select a point or click to define the radius");
    s.hover(v(12.0, 8.0), 0.0);
    lock(s, "lf_radius", FieldValue::Length(5.0));
    assert_eq!(s.active_id(), None);
}

#[test]
fn an_elongated_hole_is_well_defined_and_pads() {
    let mut s = sketcher();
    elongated_hole(&mut s);
    let e = elements(&s);
    assert_eq!(e.len(), 5);
    assert_eq!(e[4].role, ElementRole::Construction, "the centre axis");
    let (c, _, _, r, sweep) = arc(&e[1]);
    assert!(near(c, v(30.0, 0.0)) && (r - 5.0).abs() < 1e-9 && (sweep - PI).abs() < 1e-9);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        4
    );
    // The first centre is on the origin (an exact click on it), length and
    // radius typed: the direction of the axis remains.
    assert_eq!(solved(&s), (Status::Under, 1));
    // A horizontal axis: fully defined.
    s.click_element(e[4].id, false);
    s.run("constraint_dialog");
    s.set_field("c_horizontal", FieldValue::Bool(true));
    s.ok();
    assert_eq!(solved(&s), (Status::Iso, 0));
    let pad = pad(&mut s, 4.0);
    let exact = (300.0 + 25.0 * PI) * 4.0;
    // 64 segments per turn: the mesh lies within a sagitta of the arcs.
    let error = (volume(&s, pad) - exact).abs();
    assert!(error < 2e-3 * exact, "{}", volume(&s, pad));
    let shape = s.cx.build.shape(pad).unwrap();
    assert_eq!(shape.solid.faces.len(), 6);
}

/// A Cylindrical Elongated Hole around the origin: centre-line radius 40
/// from 30 degrees, swept 90 degrees, ends of radius 5, all typed.
fn cylindrical_hole(s: &mut Session) {
    assert!(s.run("cylindrical_elongated_hole"));
    s.point(v(0.0, 0.0), 0.0);
    lock(s, "lf_radius", FieldValue::Length(40.0));
    lock(s, "lf_angle", FieldValue::Angle(PI / 6.0));
    s.hover(v(0.0, 40.0), 0.0);
    lock(s, "lf_sweep", FieldValue::Angle(FRAC_PI_2));
    assert_eq!(s.prompt(), "Select a point or click to define the radius");
    s.hover(v(0.0, 48.0), 0.0);
    lock(s, "lf_radius", FieldValue::Length(5.0));
    assert_eq!(s.active_id(), None);
}

/// Checks the joints of the slot: every end of the chain on the next, the
/// ends' centres on the ends of the centre line, the arcs around its centre
/// and the ends' radius half the arcs' difference; returns (centre-line
/// radius, radius of the ends, sweep).
fn check_cylindrical_hole(e: &[Element]) -> (f64, f64, f64) {
    let a: Vec<_> = e.iter().take(5).map(arc).collect();
    let (c, p1, p2, radius, sweep) = a[4];
    // outer.end = end2.start, end2.end = inner.end, inner.start =
    // end1.start, end1.end = outer.start
    for (x, y) in [
        (a[0].2, a[1].1),
        (a[1].2, a[2].2),
        (a[2].1, a[3].1),
        (a[3].2, a[0].1),
    ] {
        assert!(x.distance(y) < 1e-7, "{x} {y}");
    }
    assert!(a[0].0.distance(c) < 1e-7 && a[2].0.distance(c) < 1e-7);
    assert!(a[3].0.distance(p1) < 1e-7 && a[1].0.distance(p2) < 1e-7);
    let r = a[1].3;
    assert!((a[3].3 - r).abs() < 1e-7);
    assert!(
        (a[0].3 - (radius + r)).abs() < 1e-7,
        "{} {radius} {r}",
        a[0].3
    );
    assert!((a[2].3 - (radius - r)).abs() < 1e-7);
    // Outer and inner arcs span the centre line, the ends half a turn.
    assert!((a[0].4 - sweep).abs() < 1e-7 && (a[2].4 - sweep).abs() < 1e-7);
    assert!((a[1].4 - PI).abs() < 1e-7 && (a[3].4 - PI).abs() < 1e-7);
    (radius, r, sweep)
}

#[test]
fn a_cylindrical_elongated_hole_is_well_defined_and_pads() {
    let mut s = sketcher();
    cylindrical_hole(&mut s);
    let e = elements(&s);
    assert_eq!(e.len(), 6);
    assert_eq!(e[4].role, ElementRole::Construction, "the centre-line arc");
    assert_eq!(e[5].role, ElementRole::Construction, "its start radius");
    assert!(e[..4].iter().all(|e| e.role == ElementRole::Standard));
    let (radius, r, sweep) = check_cylindrical_hole(&e);
    assert!((radius - 40.0).abs() < 1e-9 && (r - 5.0).abs() < 1e-9);
    assert!((sweep - FRAC_PI_2).abs() < 1e-9);
    let (_, p1, _, _, _) = arc(&e[4]);
    assert!(near(p1, v(40.0 * (PI / 6.0).cos(), 20.0)), "{p1}");
    let n = |f: &dyn Fn(&ConstraintKind) -> bool| count(&s, f);
    assert_eq!(n(&|k| matches!(k, ConstraintKind::Tangent { .. })), 4);
    assert_eq!(n(&|k| matches!(k, ConstraintKind::Concentric { .. })), 1);
    assert_eq!(n(&|k| matches!(k, ConstraintKind::Radius { .. })), 2);
    // The centre is on the origin (an exact click on it), both radii typed:
    // the start angle and the sweep remain, nothing is over-defined.
    assert_eq!(solved(&s), (Status::Under, 2));
    let pad = pad(&mut s, 4.0);
    // An annular sector and two half discs.
    let area = 0.5 * FRAC_PI_2 * (45.0f64.powi(2) - 35.0f64.powi(2)) + PI * 25.0;
    let exact = area * 4.0;
    let error = (volume(&s, pad) - exact).abs();
    assert!(error < 2e-3 * exact, "{} {exact}", volume(&s, pad));
    let shape = s.cx.build.shape(pad).unwrap();
    assert_eq!(shape.solid.faces.len(), 6);
}

#[test]
fn a_cylindrical_elongated_hole_runs_clockwise_past_half_a_turn() {
    let mut s = sketcher();
    assert!(s.run("cylindrical_elongated_hole"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(30.0, 0.0), 0.0);
    // The cursor turns clockwise through 240 degrees.
    let at = |deg: f64| {
        let a = f64::to_radians(deg);
        v(30.0 * a.cos(), 30.0 * a.sin())
    };
    for deg in [-30.0, -90.0, -150.0, -210.0] {
        s.hover(at(deg), 0.0);
    }
    s.point(at(-240.0), 0.0);
    // The cursor is 4 outside the centre line: ends of radius 4.
    s.hover(v(0.0, -34.0), 0.0);
    let radius = s
        .live_fields()
        .into_iter()
        .find(|f| f.key == "lf_radius")
        .map(|f| f.value);
    assert!(
        matches!(radius, Some(FieldValue::Length(r)) if (r - 4.0).abs() < 1e-9),
        "{radius:?}"
    );
    s.point(v(0.0, -34.0), 0.0);
    assert_eq!(s.active_id(), None);
    let e = elements(&s);
    let (radius, r, sweep) = check_cylindrical_hole(&e);
    assert!((radius - 30.0).abs() < 1e-9 && (r - 4.0).abs() < 1e-9);
    assert!((sweep - f64::to_radians(240.0)).abs() < 1e-9, "{sweep}");
    // Stored counter-clockwise: from the end click to the start click.
    let (_, p1, p2, _, _) = arc(&e[4]);
    assert!(near(p1, at(-240.0)) && near(p2, v(30.0, 0.0)), "{p1} {p2}");
    // Centre on the origin, the start click on the H axis (a click on a
    // curve puts the point on it): radii and sweep free.
    assert_eq!(solved(&s), (Status::Under, 3));
    let pad = pad(&mut s, 2.0);
    let area = 0.5 * f64::to_radians(240.0) * (34.0f64.powi(2) - 26.0f64.powi(2)) + PI * 16.0;
    let exact = area * 2.0;
    assert!(
        (volume(&s, pad) - exact).abs() < 2e-3 * exact,
        "{}",
        volume(&s, pad)
    );
}

#[test]
fn a_cylindrical_elongated_hole_refuses_ends_too_wide_and_says_why() {
    let mut s = sketcher();
    assert!(s.run("cylindrical_elongated_hole"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(10.0, 0.0), 0.0);
    s.hover(v(0.0, 10.0), 0.0);
    lock(&mut s, "lf_sweep", FieldValue::Angle(FRAC_PI_2));
    // Ends of radius 15 on an arc of radius 10: no inner arc.
    s.hover(v(25.0, 0.0), 0.0);
    let why = "The radius of the ends must be smaller than the radius of the arc";
    assert_eq!(s.prompt(), why);
    assert!(s.rubber().is_empty());
    s.point(v(25.0, 0.0), 0.0);
    lock(&mut s, "lf_radius", FieldValue::Length(10.0));
    assert_eq!(s.prompt(), why);
    assert_eq!(s.active_id(), Some("cylindrical_elongated_hole"));
    assert!(elements(&s).is_empty(), "nothing made");
    // A smaller value is taken.
    lock(&mut s, "lf_radius", FieldValue::Length(3.0));
    assert_eq!(s.active_id(), None);
    assert_eq!(elements(&s).len(), 6);

    // Nearly a full turn: ends of radius 6 meet across the 30 degree gap of
    // an arc of radius 20 (they touch above 5.18); radius 4 fits.
    s.run("cylindrical_elongated_hole");
    s.point(v(100.0, 0.0), 0.0);
    s.point(v(120.0, 0.0), 0.0);
    lock(
        &mut s,
        "lf_sweep",
        FieldValue::Angle(f64::to_radians(330.0)),
    );
    s.hover(v(126.0, 0.0), 0.0);
    assert_eq!(
        s.prompt(),
        "The ends would overlap across the gap of the arc: shorten the arc or narrow the hole"
    );
    s.point(v(126.0, 0.0), 0.0);
    assert_eq!(elements(&s).len(), 6);
    s.point(v(124.0, 0.0), 0.0);
    assert_eq!(elements(&s).len(), 12);
    let (_, r, sweep) = check_cylindrical_hole(&elements(&s)[6..]);
    assert!((r - 4.0).abs() < 1e-9 && (sweep - f64::to_radians(330.0)).abs() < 1e-9);
}

#[test]
fn a_cylindrical_elongated_hole_keeps_its_shape_under_edits_and_drags() {
    let mut s = sketcher();
    cylindrical_hole(&mut s);
    let radius_of = |s: &Session, element: usize| {
        let id = elements(s)[element].id;
        sketch(s)
            .constraints
            .iter()
            .find(|c| {
                matches!(c.kind, ConstraintKind::Radius { circle, .. } if circle == Ref::curve(id))
            })
            .unwrap()
            .id
    };
    // Wider ends, a larger centre line: the arcs follow.
    let ends = radius_of(&s, 3);
    s.edit_constraint(ends);
    s.set_field("f_value", FieldValue::Length(8.0));
    s.ok();
    assert_eq!(s.error, None);
    let (radius, r, _) = check_cylindrical_hole(&elements(&s));
    assert!((radius - 40.0).abs() < 1e-9 && (r - 8.0).abs() < 1e-9);
    let line = radius_of(&s, 4);
    s.edit_constraint(line);
    s.set_field("f_value", FieldValue::Length(60.0));
    s.ok();
    let (radius, r, sweep) = check_cylindrical_hole(&elements(&s));
    assert!((radius - 60.0).abs() < 1e-9 && (r - 8.0).abs() < 1e-9);
    assert!((sweep - FRAC_PI_2).abs() < 1e-9);
    // Ends as wide as the centre line: the inner arc would vanish; nothing
    // moves.
    let before = elements(&s);
    s.edit_constraint(ends);
    s.set_field("f_value", FieldValue::Length(60.0));
    s.ok();
    let after = elements(&s);
    assert!(
        before.iter().zip(&after).all(|(a, b)| a.curve == b.curve),
        "the slot did not change"
    );
    // The solver reports the sketch inconsistent until the value is
    // corrected, as for any dimension that cannot be met.
    assert_eq!(solved(&s).0, Status::Inconsistent);
    s.edit_constraint(ends);
    s.set_field("f_value", FieldValue::Length(8.0));
    s.ok();
    assert_eq!(solved(&s).0, Status::Under);
    // Dragging the end of the centre line sweeps the slot further.
    let e = elements(&s);
    assert!(s.drag_start());
    // The mouse moves in small steps, as the view reports it (the solver
    // follows steps of a few degrees, as for the straight slot).
    for step in 1..=25 {
        let a = f64::to_radians(120.0 + 2.0 * step as f64);
        s.drag(&[crate::constrain::Drag {
            point: Ref::end(e[4].id),
            to: v(60.0 * a.cos(), 60.0 * a.sin()),
        }]);
    }
    s.drag_end();
    let (radius, r, sweep) = check_cylindrical_hole(&elements(&s));
    assert!((radius - 60.0).abs() < 1e-9 && (r - 8.0).abs() < 1e-9);
    assert!((sweep - f64::to_radians(140.0)).abs() < 1e-6, "{sweep}");
    let pad = pad(&mut s, 3.0);
    let exact = (0.5 * sweep * (68.0f64.powi(2) - 52.0f64.powi(2)) + PI * 64.0) * 3.0;
    assert!((volume(&s, pad) - exact).abs() < 2e-3 * exact);
}

#[test]
fn a_cylindrical_elongated_hole_is_one_undo_step_and_survives_save_and_open() {
    let mut s = sketcher();
    cylindrical_hole(&mut s);
    let constraints = sketch(&s).constraints.len();
    s.run("undo");
    assert!(elements(&s).is_empty());
    assert!(sketch(&s).constraints.is_empty());
    s.run("redo");
    assert_eq!(elements(&s).len(), 6);
    assert_eq!(sketch(&s).constraints.len(), constraints);
    let pad = pad(&mut s, 4.0);
    let before = volume(&s, pad);
    let mut back = Session::new();
    assert!(back.opened(&s.document_text(), None));
    assert!(back.cx.build.errors.is_empty());
    let shape = back.cx.build.shape(pad).expect("the pad after opening");
    assert!((shape.mesh.volume() - before).abs() < 1e-9);
}

#[test]
fn a_hexagon_has_equal_sides_on_a_construction_circle() {
    let mut s = sketcher();
    s.run("polygon");
    s.point(v(0.0, 0.0), 0.0);
    lock(&mut s, "lf_radius", FieldValue::Length(10.0));
    lock(&mut s, "lf_angle", FieldValue::Angle(0.0));
    let e = elements(&s);
    assert_eq!(e.len(), 7);
    assert_eq!(e[6].role, ElementRole::Construction);
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Equal { .. })), 5);
    // Centre on the origin, radius typed: the rotation remains.
    assert_eq!(solved(&s), (Status::Under, 1));
    let summary = crate::commands::summarize(sketch(&s));
    assert_eq!(summary.closed_profiles, 1);
    let pad = pad(&mut s, 1.0);
    let area = 1.5 * 3.0f64.sqrt() * 100.0;
    assert!((volume(&s, pad) - area).abs() < 1e-6);
}

// ---- profile --------------------------------------------------------------------

/// A slot drawn with Profile: line, tangent arc, line, tangent arc closing on
/// the first point.
fn profile_slot(s: &mut Session) {
    assert!(s.run("profile"));
    assert!(s.enabled("profile_tangent_arc"));
    assert_eq!(s.checked("profile_line"), Some(true));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(30.0, 0.3), 1.0);
    assert!(s.run("profile_tangent_arc"));
    assert_eq!(s.active_id(), Some("profile"), "an option does not end it");
    assert_eq!(s.checked("profile_tangent_arc"), Some(true));
    s.hover(v(30.0, 10.0), 0.0);
    assert!(matches!(s.rubber()[..], [SketchEntity::Arc { .. }]));
    s.point(v(30.0, 10.0), 0.0);
    s.run("profile_line");
    s.point(v(0.0, 10.0), 0.0);
    s.run("profile_tangent_arc");
    s.point(v(0.1, 0.1), 0.5);
    assert_eq!(s.active_id(), None, "closing on the first point ends it");
}

#[test]
fn profile_chains_lines_and_tangent_arcs_into_a_closed_slot() {
    let mut s = sketcher();
    assert!(!s.enabled("profile_tangent_arc"), "only while Profile runs");
    profile_slot(&mut s);
    let e = elements(&s);
    assert_eq!(e.len(), 4);
    let (c, _, _, r, sweep) = arc(&e[1]);
    assert!(near(c, v(30.0, 5.0)) && (r - 5.0).abs() < 1e-9 && (sweep - PI).abs() < 1e-9);
    let (c, _, _, _, _) = arc(&e[3]);
    assert!(near(c, v(0.0, 5.0)));
    // Four joints, the start on the origin (clicked exactly there), the first
    // line's end on the H axis (clicked within the pick distance of it) and
    // the second line's end on the V axis (clicked exactly there).
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Coincident { .. })),
        7
    );
    // Every joint is smooth, so every joint is held tangent: line to arc (the
    // tangent arc) and arc to line (the line clicked along the arc's end
    // direction). The closing join follows from the two horizontal lines and
    // the tangent start of the closing arc, so its tangency would be redundant
    // and is left out.
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        3
    );
    // The first line lies on the H axis by its two ends, so only the
    // second one needs its Horizontal.
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        1,
        "{:#?}",
        kinds(&s)
    );
    let summary = crate::commands::summarize(sketch(&s));
    assert_eq!((summary.closed_profiles, summary.open_ends), (1, 0));
    // Every join is held tangent, so only the slot's length and its
    // radius remain free.
    assert_eq!(solved(&s), (Status::Under, 2));
    // The whole chain is one undo step.
    s.run("undo");
    assert!(elements(&s).is_empty());
    s.run("redo");
    let pad = pad(&mut s, 2.0);
    let exact = (300.0 + 25.0 * PI) * 2.0;
    // 64 segments per turn: the mesh lies within a sagitta of the arcs.
    assert!((volume(&s, pad) - exact).abs() < 2e-3 * exact);
}

#[test]
fn profile_ends_open_on_double_click_or_esc_and_repeats_when_sticky() {
    let mut s = sketcher();
    s.run_sticky("profile");
    click(&mut s, &[(0.0, 0.0), (10.0, 5.0), (20.0, 0.0)]);
    // A double-click: its clicks land on the end (nothing added), then it ends.
    s.point(v(20.0, 0.0), 0.0);
    s.double_click();
    assert_eq!(elements(&s).len(), 2);
    assert_eq!(
        s.active_id(),
        Some("profile"),
        "sticky: a new profile starts"
    );
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate the start point of the profile"
    );
    click(&mut s, &[(0.0, 50.0), (10.0, 55.0)]);
    s.cancel();
    assert_eq!(elements(&s).len(), 3, "Esc keeps what was drawn");
    assert_eq!(s.sticky(), None);
    // Typed length and angle on the next line.
    s.run("profile");
    s.point(v(0.0, 100.0), 0.0);
    lock(&mut s, "lf_length", FieldValue::Length(12.0));
    lock(&mut s, "lf_angle", FieldValue::Angle(PI / 6.0));
    let last = (elements(&s).last().unwrap()).clone();
    match last.curve {
        SketchEntity::Line { a, b } => {
            assert!((a.distance(b) - 12.0).abs() < 1e-9);
            assert!(((b - a).to_angle() - PI / 6.0).abs() < 1e-9);
        }
        _ => unreachable!(),
    }
    assert_eq!(s.active_id(), Some("profile"));
    // Three point arc mode: a point on the arc, then its end.
    s.run("profile_arc_3pt");
    let from = match last.curve {
        SketchEntity::Line { b, .. } => b,
        _ => unreachable!(),
    };
    s.point(from + v(5.0, 5.0), 0.0);
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate the end point of the arc"
    );
    s.point(from + v(10.0, 0.0), 0.0);
    assert!(matches!(
        elements(&s).last().unwrap().curve,
        SketchEntity::Arc { .. }
    ));
    s.double_click();
    assert_eq!(s.active_id(), None);
    assert_ne!(solved(&s).0, Status::Inconsistent);
}

#[test]
fn a_fully_dimensioned_profile_slot_is_iso() {
    let mut s = sketcher();
    profile_slot(&mut s);
    let e = elements(&s);
    let sketch_id = s.cx.active_sketch.unwrap();
    {
        let sk = s.cx.doc.sketch_mut(sketch_id).unwrap();
        // Profile made every join tangent (the second line was clicked
        // along the first arc's end): the length and the radius remain.
        sk.constrain(ConstraintKind::Length {
            line: Ref::curve(e[0].id),
            value: 30.0,
        });
        sk.constrain(ConstraintKind::Radius {
            circle: Ref::curve(e[1].id),
            value: 6.0,
        });
    }
    s.run("sketch_status");
    s.cancel();
    assert_eq!(solved(&s), (Status::Iso, 0));
    let (c, _, _, r, _) = arc(&elements(&s)[3]);
    assert!(near(c, v(0.0, 6.0)) && (r - 6.0).abs() < 1e-9);
}

/// Types a point into the Sketch Tools value bar (H, then V).
fn type_point(s: &mut Session, (x, y): (f64, f64)) {
    lock(s, "lf_h", FieldValue::Length(x));
    lock(s, "lf_v", FieldValue::Length(y));
}

/// (horizontal, vertical) constraint counts.
fn levels(s: &Session) -> (usize, usize) {
    (
        count(s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        count(s, |k| matches!(k, ConstraintKind::Vertical { .. })),
    )
}

/// Every line with a Horizontal (Vertical) constraint is exactly so.
fn assert_levels_hold(s: &Session) {
    let sk = sketch(s);
    for k in kinds(s) {
        let (line, horizontal) = match k {
            ConstraintKind::Horizontal { line } => (line, true),
            ConstraintKind::Vertical { line } => (line, false),
            _ => continue,
        };
        let e = sk.element(line.element().unwrap()).unwrap();
        let SketchEntity::Line { a, b } = e.curve else {
            panic!("not a line")
        };
        let off = if horizontal { a.y - b.y } else { a.x - b.x };
        assert!(off.abs() < 1e-9, "{e:?} is no longer level");
    }
}

#[test]
fn typed_profile_points_get_the_same_horizontal_and_vertical_as_clicks() {
    // An L of three segments, once clicked and once typed (off the axes: a
    // click on an axis lies on it).
    let pts = [(5.0, 5.0), (45.0, 5.0), (45.0, 25.0), (15.0, 25.0)];
    let mut clicked = sketcher();
    assert!(clicked.run("profile"));
    click(&mut clicked, &pts);
    clicked.double_click();
    let mut typed = sketcher();
    assert!(typed.run("profile"));
    for p in pts {
        type_point(&mut typed, p);
    }
    assert_eq!(typed.active_id(), Some("profile"), "typed points continue");
    typed.double_click();
    assert_eq!(elements(&typed).len(), 3);
    assert_eq!(levels(&clicked), (2, 1));
    assert_eq!(levels(&typed), levels(&clicked));
    // A typed rectangle closing on its first point: the closing side is
    // vertical like the others, and nothing is redundant.
    let mut s = sketcher();
    assert!(s.run("profile"));
    for p in [
        (5.0, 5.0),
        (45.0, 5.0),
        (45.0, 25.0),
        (5.0, 25.0),
        (5.0, 5.0),
    ] {
        type_point(&mut s, p);
    }
    assert_eq!(s.active_id(), None, "closing ends the profile");
    assert_eq!(levels(&s), (2, 2));
    assert_ne!(solved(&s).0, Status::Over);
    // Only one coordinate typed, the cursor nearly level: SmartPick
    // straightens along the free coordinate.
    assert!(s.run("profile"));
    type_point(&mut s, (100.0, 0.0));
    lock(&mut s, "lf_h", FieldValue::Length(130.0));
    s.point(v(117.0, 0.4), 1.0);
    s.double_click();
    match elements(&s).last().unwrap().curve.clone() {
        SketchEntity::Line { a, b } => {
            assert!(near(a, v(100.0, 0.0)) && near(b, v(130.0, 0.0)), "{a} {b}")
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(levels(&s), (3, 2));
}

#[test]
fn a_typed_line_gets_horizontal_or_vertical_like_a_clicked_one() {
    let mut s = sketcher();
    assert!(s.run("line"));
    type_point(&mut s, (10.0, 10.0));
    type_point(&mut s, (30.0, 10.0));
    assert!(s.run("line"));
    type_point(&mut s, (50.0, 10.0));
    type_point(&mut s, (50.0, 40.0));
    // A typed angle stays an angle dimension, not a level constraint.
    assert!(s.run("line"));
    type_point(&mut s, (70.0, 10.0));
    lock(&mut s, "lf_length", FieldValue::Length(10.0));
    lock(&mut s, "lf_angle", FieldValue::Angle(0.0));
    assert_eq!(elements(&s).len(), 3);
    assert_eq!(levels(&s), (1, 1));
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Angle { .. })), 1);
}

#[test]
fn a_distance_edit_on_a_typed_step_profile_keeps_its_lines_level() {
    // The stepped half-section of a shaft typed point by point, then the middle
    // step's distance from the H axis changed.
    let mut s = sketcher();
    assert!(s.run("profile"));
    for p in [
        (0.0, 0.0),
        (0.0, 10.0),
        (30.0, 10.0),
        (30.0, 15.0),
        (80.0, 15.0),
        (80.0, 10.0),
        (110.0, 10.0),
        (110.0, 0.0),
        (0.0, 0.0),
    ] {
        type_point(&mut s, p);
    }
    assert_eq!(s.active_id(), None);
    let e = elements(&s);
    assert_eq!(e.len(), 8);
    // Every segment is held level, the closing one too: six by H or V, the
    // first and the closing one by their typed points on the axes ((0, 10) on
    // the V axis, (110, 0) on the H axis), where an H or V would be redundant.
    assert_eq!(levels(&s), (3, 3));
    let on_axis = |s: &Session, axis: Ref| {
        count(
            s,
            |k| matches!(k, ConstraintKind::Coincident { a, b } if *a == axis || *b == axis),
        )
    };
    assert_eq!((on_axis(&s, Ref::H_AXIS), on_axis(&s, Ref::V_AXIS)), (1, 1));
    assert_ne!(solved(&s).0, Status::Over);
    let middle = e[3].id;
    // The quick Constraint: the middle line and the H axis, placed beside it.
    assert!(s.run("constraint"));
    s.click_element(middle, false);
    s.click_point(Ref::H_AXIS, false);
    s.point(v(55.0, 25.0), 0.0);
    assert_eq!(s.error, None);
    let c = sketch(&s).constraints.last().unwrap().clone();
    assert!(
        matches!(c.kind, ConstraintKind::Distance { value, .. } if (value - 15.0).abs() < 1e-9),
        "{c:?}"
    );
    for value in [16.0, 15.0] {
        s.edit_constraint(c.id);
        s.set_field("f_value", FieldValue::Length(value));
        s.ok();
        assert_eq!(s.error, None);
        assert_levels_hold(&s);
        match sketch(&s).element(middle).unwrap().curve.clone() {
            SketchEntity::Line { a, b } => {
                assert!((a.y - value).abs() < 1e-9 && (b.y - value).abs() < 1e-9)
            }
            other => panic!("{other:?}"),
        }
    }
    let pad = pad(&mut s, 2.0);
    let area = 30.0 * 10.0 + 50.0 * 15.0 + 30.0 * 10.0;
    assert!((volume(&s, pad) - area * 2.0).abs() < 1e-6);
}

// ---- naming ---------------------------------------------------------------------

#[test]
fn a_sketch_on_a_face_of_an_arc_pad_survives_a_radius_change() {
    let mut s = sketcher();
    elongated_hole(&mut s);
    let bottom = elements(&s)[0].id;
    let radius = sketch(&s)
        .constraints
        .iter()
        .find(|c| matches!(c.kind, ConstraintKind::Radius { .. }))
        .unwrap()
        .id;
    let pad1 = pad(&mut s, 10.0);
    // A sketch on the flat side swept by the bottom line (y = -5).
    let shape = s.cx.build.shape(pad1).unwrap();
    let side = (0..shape.faces.len())
        .find(|&f| shape.faces[f].role == Role::Side && shape.faces[f].element == bottom)
        .unwrap();
    s.click_empty();
    s.click_sub(pad1, SubRef::Face(side), false);
    assert!(s.run("sketch"));
    let sketch2 = s.cx.active_sketch.unwrap();
    let plane = s.cx.sketch_plane(sketch2).unwrap();
    assert!((plane.origin.y + 5.0).abs() < 1e-9);
    s.run("rectangle");
    let local = |p: glam::DVec3| plane.project(p);
    let (a, b) = (
        local(glam::DVec3::new(10.0, -5.0, 2.0)),
        local(glam::DVec3::new(20.0, -5.0, 8.0)),
    );
    s.point(a, 0.0);
    s.point(b, 0.0);
    let pad2 = pad(&mut s, 3.0);
    // Edit the hole's radius: the side face moves, the second sketch follows.
    let sketch1 = id_of(&s, "Sketch.1");
    s.activate(sketch1);
    s.edit_constraint(radius);
    s.set_field("f_value", FieldValue::Length(8.0));
    s.ok();
    s.run("exit_sketch");
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let plane = s.cx.sketch_plane(sketch2).unwrap();
    assert!((plane.origin.y + 8.0).abs() < 1e-9, "{}", plane.origin);
    let ys: Vec<f64> =
        s.cx.build
            .shape(pad2)
            .unwrap()
            .solid
            .vertices
            .iter()
            .map(|p| p.y)
            .collect();
    let min = ys.iter().copied().fold(f64::MAX, f64::min);
    assert!((min + 11.0).abs() < 1e-9, "{min}");
}

// ---- constraints offered for arcs and points --------------------------------

fn rows(s: &mut Session, picks: &[crate::command::SelItem]) -> Vec<&'static str> {
    s.cancel();
    s.cx.selection = picks.to_vec();
    s.run("constraint_dialog");
    let rows = s
        .dialog()
        .unwrap()
        .iter()
        .filter(|f| matches!(f.value, FieldValue::Bool(_)))
        .map(|f| f.key)
        .collect();
    s.cancel();
    s.cx.selection.clear();
    rows
}

#[test]
fn the_constraint_tools_offer_the_right_kinds_for_arcs_and_points() {
    use crate::command::SelItem;
    let mut s = sketcher();
    s.run("arc_3pt");
    click(&mut s, &[(10.0, 0.0), (0.0, 10.0), (-10.0, 0.0)]);
    s.run("line");
    click(&mut s, &[(-20.0, 12.0), (20.0, 13.0)]);
    s.run("point");
    s.point(v(30.0, 30.0), 0.0);
    let e = elements(&s);
    let sketch = s.cx.active_sketch.unwrap();
    let curve = |i: usize| SelItem::Element {
        sketch,
        id: e[i].id,
    };
    let point = |at: Ref| SelItem::Point { sketch, at };
    // An arc's length and angle too.
    assert_eq!(
        rows(&mut s, &[curve(0)]),
        ["c_radius", "c_diameter", "c_length", "c_arc_angle", "c_fix"]
    );
    // A Distance from the centre too.
    assert_eq!(
        rows(&mut s, &[curve(0), curve(1)]),
        ["c_distance", "c_tangent"]
    );
    assert_eq!(
        rows(&mut s, &[curve(2), curve(0)]),
        ["c_distance", "c_coincident", "c_concentric"]
    );
    assert_eq!(
        rows(&mut s, &[point(Ref::end(e[0].id)), point(Ref::ORIGIN)]),
        ["c_distance", "c_distance_h", "c_distance_v", "c_coincident"]
    );
    // The quick Constraint on an arc is its radius; Contact of an arc and a
    // line is a tangency, kept on the side it was drawn.
    s.run("constraint");
    s.click_element(e[0].id, false);
    s.point(v(0.0, 20.0), 0.0);
    assert!(kinds(&s)
        .iter()
        .any(|k| matches!(k, ConstraintKind::Radius { value, .. } if (value - 10.0).abs() < 1e-9)));
    s.run("contact");
    s.click_element(e[1].id, false);
    s.click_element(e[0].id, false);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        1
    );
    assert_ne!(solved(&s).0, Status::Inconsistent);
    let (c, _, _, r, _) = arc(&elements(&s)[0]);
    let (a, b) = match elements(&s)[1].curve {
        SketchEntity::Line { a, b } => (a, b),
        _ => unreachable!(),
    };
    let d = (b - a).perp_dot(c - a) / a.distance(b);
    assert!((d.abs() - r).abs() < 1e-9, "touching: {d} {r}");
    assert!(d < 0.0, "the arc stays below the line");
}

/// The shown value of live field `key`, and whether it is locked.
fn live(s: &Session, key: &str) -> (f64, bool) {
    let f = s
        .live_fields()
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no field {key}"));
    match f.value {
        FieldValue::Length(v) | FieldValue::Angle(v) => (v, f.locked),
        other => panic!("{other:?}"),
    }
}

#[test]
fn typed_values_and_the_fields_beside_them_agree_with_the_point_to_be_made() {
    // On a blade-like chain, values passed on with Tab hold, and the fields
    // that were not typed show the point the locked ones make.
    let mut s = sketcher();
    s.run("profile");
    click(&mut s, &[(8.0, 2.0), (40.0, 6.0)]);
    s.hover(v(50.0, 30.0), 0.0);
    s.set_live_held("lf_h", Some(FieldValue::Length(42.0)));
    s.set_live_held("lf_v", Some(FieldValue::Length(-3.0)));
    assert_eq!(elements(&s).len(), 1, "Tab places nothing");
    let (len, _) = live(&s, "lf_length");
    let (ang, _) = live(&s, "lf_angle");
    assert!((len - v(2.0, -9.0).length()).abs() < 1e-9, "{len}");
    assert!((ang - (-9.0f64).atan2(2.0)).abs() < 1e-9, "{ang}");
    // A length typed after H and V contradicts them: the newest value wins,
    // the oldest lock (H) lets go; V and the length together still fix a
    // point, on the cursor's side, and every field shows it.
    s.set_live_held("lf_length", Some(FieldValue::Length(10.0)));
    assert_eq!(live(&s, "lf_length"), (10.0, true));
    assert_eq!(live(&s, "lf_v"), (-3.0, true));
    let (h, h_locked) = live(&s, "lf_h");
    assert!(!h_locked, "H was overruled");
    assert!((h - (40.0 + 19f64.sqrt())).abs() < 1e-9, "{h}");
    // The angle completes it; Enter (`set_live`) places the point there.
    s.set_live("lf_angle", Some(FieldValue::Angle(0.0)));
    match elements(&s).last().unwrap().curve {
        SketchEntity::Line { a, b } => {
            assert!(near(a, v(40.0, 6.0)), "{a}");
            assert!(near(b, v(50.0, 6.0)), "{b}");
        }
        ref other => panic!("{other:?}"),
    }
    // Only the length the user kept became a dimension: none for H / V.
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Length { value, .. } if *value == 10.0)
        ),
        1
    );
    // The reverse: length and angle locked, then H typed: the oldest (the
    // length) goes, the angle and H fix the point on the ray.
    s.set_live_held("lf_length", Some(FieldValue::Length(20.0)));
    s.set_live_held("lf_angle", Some(FieldValue::Angle(PI / 4.0)));
    s.set_live_held("lf_h", Some(FieldValue::Length(60.0)));
    assert!(!live(&s, "lf_length").1);
    assert_eq!(live(&s, "lf_h"), (60.0, true));
    let (ang, a_locked) = live(&s, "lf_angle");
    assert!(a_locked && (ang - PI / 4.0).abs() < 1e-12, "{ang}");
    let (len, _) = live(&s, "lf_length");
    let (y, _) = live(&s, "lf_v");
    assert!((y - 16.0).abs() < 1e-9, "{y}");
    assert!((len - 200f64.sqrt()).abs() < 1e-9, "{len}");
}
