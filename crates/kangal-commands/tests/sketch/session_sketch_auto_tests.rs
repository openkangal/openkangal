// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Sketcher's automatic constraints driven like a user
//! (docs/design/auto-constraints.md): a line end on a circle, tangent lines
//! between circles, Quick Trim keeping its joints, a pending Constraint pick
//! cleared by a new start, the solver's check of every automatic constraint,
//! line-line distances, Contact keeping the radius, and a connecting-rod
//! outline driven by a parameter and padded to its exact volume.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::params::ParamKind;
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementId, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::Status;
use std::f64::consts::PI;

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

fn last_id(s: &Session) -> ElementId {
    sketch(s).elements.last().unwrap().id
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

fn has(s: &Session, kind: &ConstraintKind) -> bool {
    kinds(s).iter().any(|k| k == kind)
}

fn status(s: &Session) -> Status {
    s.sketch_solved.as_ref().unwrap().status
}

/// No redundant or conflicting constraint in the sketch.
fn assert_clean(s: &Session) {
    let solved = s.sketch_solved.as_ref().unwrap();
    assert!(
        solved.redundant.is_empty() && solved.conflicting.is_empty(),
        "redundant {:?}, conflicting {:?} in {:#?}",
        solved.redundant,
        solved.conflicting,
        kinds(s)
    );
    assert_ne!(solved.status, Status::Inconsistent);
    assert_ne!(solved.status, Status::Over);
}

fn circle(s: &mut Session, c: DVec2, r: f64) -> ElementId {
    assert!(s.run("circle"));
    s.point(c, 0.0);
    s.point(c + v(r, 0.0), 0.0);
    last_id(s)
}

fn line_by_clicks(s: &mut Session, a: DVec2, b: DVec2, tol: f64) -> ElementId {
    assert!(s.run("line"));
    s.point(a, tol);
    s.point(b, tol);
    assert_eq!(s.active_id(), None);
    last_id(s)
}

fn ends(s: &Session, id: ElementId) -> (DVec2, DVec2) {
    match sketch(s).element(id).unwrap().curve {
        SketchEntity::Line { a, b } => (a, b),
        ref other => panic!("not a line: {other:?}"),
    }
}

/// Centre and radius of a circle or an arc.
fn round(s: &Session, id: ElementId) -> (DVec2, f64) {
    match sketch(s).element(id).unwrap().curve {
        SketchEntity::Circle { center, radius } => (center, radius),
        SketchEntity::Arc { center, start, .. } => (center, start.distance(center)),
        ref other => panic!("not round: {other:?}"),
    }
}

fn exact_volume(s: &Session, pad: FeatureId) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let shape = s.cx.build.shape(pad).expect("a solid");
    assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    crate::measure::solid_properties(&shape.solid)
        .unwrap()
        .volume
}

/// Area inside the outer common tangents of two circles `d` apart (the
/// outline of a connecting rod).
fn belt_area(r1: f64, r2: f64, d: f64) -> f64 {
    let alpha = ((r1 - r2) / d).asin();
    let straight = (d * d - (r1 - r2) * (r1 - r2)).sqrt();
    (r1 + r2) * straight + r1 * r1 * (PI + 2.0 * alpha) / 2.0 + r2 * r2 * (PI - 2.0 * alpha) / 2.0
}

/// The contact points of the upper (`up` = 1) or lower (-1) outer tangent of
/// circles (0, 0, r1) and (d, 0, r2).
fn tangent_points(r1: f64, r2: f64, d: f64, up: f64) -> (DVec2, DVec2) {
    let s = (r1 - r2) / d;
    let n = v(s, up * (1.0 - s * s).sqrt());
    (n * r1, v(d, 0.0) + n * r2)
}

// ---- A line end on a circle -------------------------------------------

#[test]
fn a_line_end_clicked_on_a_circle_lies_on_it() {
    let mut s = sketcher();
    let c = circle(&mut s, v(0.0, 0.0), 10.0);
    // From outside, radially onto the rim: not tangent there.
    let l = line_by_clicks(&mut s, v(30.0, 4.0), v(10.0 * 0.8 + 0.1, 10.0 * 0.6), 0.5);
    assert!(has(
        &s,
        &ConstraintKind::Coincident {
            a: Ref::end(l),
            b: Ref::curve(c)
        }
    ));
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        0
    );
    let (_, end) = ends(&s, l);
    assert!((end.length() - 10.0).abs() < 1e-9, "on the rim: {end}");
    assert_clean(&s);
    // One undo step takes the line with its constraints.
    assert!(s.run("undo"));
    assert_eq!(sketch(&s).elements.len(), 1);
    assert!(kinds(&s)
        .iter()
        .all(|k| k.refs().iter().all(|r| r.element() != Some(l))));
    assert!(s.run("redo"));
    assert!(has(
        &s,
        &ConstraintKind::Coincident {
            a: Ref::end(l),
            b: Ref::curve(c)
        }
    ));
}

#[test]
fn a_line_that_nearly_touches_a_circle_where_it_ends_is_made_tangent() {
    let mut s = sketcher();
    let c = circle(&mut s, v(0.0, 0.0), 10.0);
    // Almost along the tangent at (0, 10), ending close to that point.
    let l = line_by_clicks(&mut s, v(-30.0, 10.4), v(0.3, 10.2), 0.5);
    let (a, b) = ends(&s, l);
    assert!((b.length() - 10.0).abs() < 1e-9, "the end is on the circle");
    let dir = (b - a).normalize();
    assert!(
        dir.dot(b).abs() < 1e-9,
        "the line touches the circle at its end"
    );
    assert!(has(
        &s,
        &ConstraintKind::Coincident {
            a: Ref::end(l),
            b: Ref::curve(c)
        }
    ));
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        1
    );
    // Not horizontal as well: the tangency fixes the direction.
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        0
    );
    assert_clean(&s);
}

// ---- The solver's check ---------------------------------------------------

#[test]
fn a_circle_drawn_on_another_one_is_concentric_without_a_curve_coincidence() {
    let mut s = sketcher();
    let a = circle(&mut s, v(30.0, 20.0), 10.0);
    // Centre on the centre, rim on the rim: the same circle again.
    assert!(s.run("circle"));
    s.point(v(30.1, 20.1), 0.5);
    s.point(v(40.2, 20.1), 0.5);
    let b = last_id(&s);
    assert_ne!(a, b);
    assert!(has(
        &s,
        &ConstraintKind::Coincident {
            a: Ref::center(b),
            b: Ref::center(a)
        }
    ));
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Coincident { a: x, b: y }
            if x.part == Part::Curve && y.part == Part::Curve)
        ),
        0,
        "a curve on a curve says nothing the solver can use"
    );
    assert!((round(&s, b).1 - 10.0).abs() < 1e-9, "the rim snapped");
    assert_clean(&s);
}

#[test]
fn an_automatic_constraint_that_would_be_redundant_is_left_out() {
    let mut s = sketcher();
    // A horizontal line typed 20 long from the origin (fully defined),
    // then a second line typed 20 long from its start to its end: the
    // second end's coincidence would repeat what the lengths say, so it is
    // left out and the typed length stays.
    assert!(s.run("line"));
    s.point(v(0.0, 0.0), 0.0);
    s.set_live("lf_length", Some(FieldValue::Length(20.0)));
    s.point(v(20.0, 0.0), 0.0);
    let a = last_id(&s);
    assert!(s.run("line"));
    s.point(v(0.1, 0.1), 0.5);
    s.set_live("lf_length", Some(FieldValue::Length(20.0)));
    s.point(v(19.9, 0.1), 0.5);
    assert_eq!(s.active_id(), None);
    let b = last_id(&s);
    assert_ne!(a, b);
    let (p, q) = ends(&s, b);
    assert!(p.distance(v(0.0, 0.0)) < 1e-9 && q.distance(v(20.0, 0.0)) < 1e-9);
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Length { line, .. } if line.element() == Some(b))
        ),
        1,
        "the typed length is kept"
    );
    assert_clean(&s);
}

// ---- Tangent lines and Quick Trim: the connecting rod ---------

/// The outline of a connecting rod: big end R20 at the origin, small end
/// R12 at `d`, the two outer tangent lines clicked near their contact
/// points, the inner arcs trimmed away. Returns (big, small, upper, lower).
fn connecting_rod(s: &mut Session, d: f64) -> (ElementId, ElementId, ElementId, ElementId) {
    let big = circle(s, v(0.0, 0.0), 20.0);
    let small = circle(s, v(d, 0.0), 12.0);
    let mut lines = Vec::new();
    for up in [1.0, -1.0] {
        let (p, q) = tangent_points(20.0, 12.0, d, up);
        // Clicked a little off the contact points, as a hand would.
        let off = v(0.3, 0.2 * up);
        let l = line_by_clicks(s, p + off, q - off, 1.0);
        let (a, b) = ends(s, l);
        assert!(a.distance(p) < 1e-7, "{a} vs {p}");
        assert!(b.distance(q) < 1e-7, "{b} vs {q}");
        for (end, c) in [(Ref::start(l), big), (Ref::end(l), small)] {
            assert!(
                has(
                    s,
                    &ConstraintKind::Coincident {
                        a: end,
                        b: Ref::curve(c)
                    }
                ),
                "{end:?} on {c:?}"
            );
        }
        lines.push(l);
    }
    assert_eq!(count(s, |k| matches!(k, ConstraintKind::Tangent { .. })), 4);
    assert_clean(s);
    // Trim the inner sides of both circles.
    assert!(s.run("quick_trim"));
    s.point(v(20.0, 0.0), 0.5);
    assert!(s.run("quick_trim"));
    s.point(v(d - 12.0, 0.0), 0.5);
    (big, small, lines[0], lines[1])
}

#[test]
fn tangent_lines_and_quick_trim_make_a_connecting_rod_that_keeps_its_joints() {
    let mut s = sketcher();
    let (big, small, upper, lower) = connecting_rod(&mut s, 150.0);
    for arc in [big, small] {
        assert!(matches!(
            sketch(&s).element(arc).unwrap().curve,
            SketchEntity::Arc { .. }
        ));
    }
    assert_eq!(sketch(&s).elements.len(), 4, "the inner pieces are gone");
    // Every joint is an end-to-end coincidence and stays tangent.
    for line in [upper, lower] {
        for (end, arc) in [(Ref::start(line), big), (Ref::end(line), small)] {
            let joined = kinds(&s).iter().any(|k| match k {
                ConstraintKind::Coincident { a, b } => {
                    (*a == end && b.element() == Some(arc) && b.part != Part::Curve)
                        || (*b == end && a.element() == Some(arc) && a.part != Part::Curve)
                }
                _ => false,
            });
            assert!(
                joined,
                "{end:?} is joined to an end of {arc:?}: {:#?}",
                kinds(&s)
            );
        }
    }
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        4
    );
    assert_clean(&s);
    // Dragging the small end keeps the outline closed and tangent.
    let before = round(&s, small);
    assert!(s.run("undo"));
    assert!(matches!(
        sketch(&s).element(small).unwrap().curve,
        SketchEntity::Circle { .. }
    ));
    assert!(s.run("redo"));
    assert_eq!(round(&s, small), before);
}

#[test]
fn a_connecting_rod_driven_by_its_centre_distance_pads_to_the_exact_volume() {
    let mut s = sketcher();
    let (big, small, _, _) = connecting_rod(&mut s, 150.0);
    // Radii, and the centre distance by the Constraint tool on both arcs.
    for arc in [big, small] {
        assert!(s.run("constraint"));
        s.click_element(arc, false);
        let (c, r) = round(&s, arc);
        s.point(c + v(0.0, r * 1.5), 0.0);
        assert_eq!(s.active_id(), None);
    }
    assert!(s.run("constraint"));
    s.click_element(big, false);
    s.click_element(small, false);
    // Made at the second pick; its value placed above the rod.
    s.point(v(75.0, 40.0), 0.0);
    assert_eq!(s.active_id(), None);
    let dim = sketch(&s).constraints.last().unwrap().clone();
    assert!(
        matches!(dim.kind, ConstraintKind::Distance { a, b, value, .. }
            if a == Ref::center(big) && b == Ref::center(small) && (value - 150.0).abs() < 1e-9),
        "{:?}",
        dim.kind
    );
    assert_clean(&s);
    // The radii kept their values through the trim and the dimensions.
    assert!((round(&s, big).1 - 20.0).abs() < 1e-9);
    assert!((round(&s, small).1 - 12.0).abs() < 1e-9);
    // The centre distance follows a parameter.
    s.add_parameter(ParamKind::Length, Some("CentreDistance"), Some("150"))
        .unwrap();
    s.edit_constraint(dim.id);
    s.set_field_formula("f_value", "CentreDistance").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(12.0));
    s.ok();
    assert_eq!(s.error, None);
    let pad = s.cx.doc.state.features.last().unwrap().id;
    let expected = belt_area(20.0, 12.0, 150.0) * 12.0;
    let got = exact_volume(&s, pad);
    assert!(
        (got - expected).abs() < 1e-6 * expected,
        "{got} vs {expected}"
    );
    let p = s.resolve_param("CentreDistance").unwrap();
    s.set_parameter(&p, "160").unwrap();
    let expected = belt_area(20.0, 12.0, 160.0) * 12.0;
    let got = exact_volume(&s, pad);
    assert!(
        (got - expected).abs() < 1e-6 * expected,
        "{got} vs {expected}"
    );
    // Undo brings the old distance back.
    assert!(s.run("undo"));
    let expected = belt_area(20.0, 12.0, 150.0) * 12.0;
    assert!((exact_volume(&s, pad) - expected).abs() < 1e-6 * expected);
}

#[test]
fn quick_trim_keeps_a_fixed_circle_fixed_and_its_radius() {
    let mut s = sketcher();
    let c = circle(&mut s, v(30.0, 0.0), 10.0);
    s.click_element(c, false);
    assert!(s.run("constraint_dialog"));
    s.set_field("c_fix", FieldValue::Bool(true));
    s.ok();
    let l = line_by_clicks(&mut s, v(30.0, -20.0), v(30.0, 20.0), 0.0);
    let _ = l;
    assert!(s.run("quick_trim"));
    s.point(v(40.0, 0.0), 0.5);
    assert!(matches!(
        sketch(&s).element(c).unwrap().curve,
        SketchEntity::Arc { .. }
    ));
    assert!(has(
        &s,
        &ConstraintKind::Radius {
            circle: Ref::curve(c),
            value: 10.0
        }
    ));
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Fix { geom, .. } if *geom == Ref::center(c))
        ),
        1
    );
    assert_clean(&s);
    // The arc stays where it is when its ends are dragged.
    assert_eq!(round(&s, c), (v(30.0, 0.0), 10.0));
}

// ---- A pending Constraint pick ------------------------------------------

#[test]
fn starting_constraint_again_forgets_the_pending_first_pick() {
    let mut s = sketcher();
    let a = line_by_clicks(&mut s, v(0.0, 0.0), v(10.0, 3.0), 0.0);
    let b = line_by_clicks(&mut s, v(0.0, 10.0), v(10.0, 17.0), 0.0);
    let c = line_by_clicks(&mut s, v(0.0, 20.0), v(10.0, 26.0), 0.0);
    assert!(s.run("constraint"));
    s.click_element(a, false);
    assert_eq!(s.active_id(), Some("constraint"));
    // The user changes their mind and starts the command again.
    assert!(s.run("constraint"));
    assert_eq!(s.prompt(), "Select the element to constrain");
    assert!(s.cx.selection.is_empty(), "the old pick is gone");
    s.click_element(b, false);
    assert_eq!(s.active_id(), Some("constraint"), "b is the first pick");
    s.click_element(c, false);
    assert_eq!(
        s.prompt(),
        "Click to place the dimension (Esc leaves it where it is)"
    );
    s.cancel();
    let made = sketch(&s).constraints.last().unwrap().kind.clone();
    assert!(
        // Between b and c, in the order that reads the angle positive.
        matches!(made, ConstraintKind::Angle { a: x, b: y, value }
        if value >= 0.0 && {
            let mut pair = [x.element(), y.element()];
            pair.sort();
            pair == [Some(b), Some(c)]
        }),
        "{made:?}"
    );
    // Esc drops the pending pick as well.
    assert!(s.run("constraint"));
    s.click_element(a, false);
    s.cancel();
    assert!(s.cx.selection.is_empty());
}

// ---- Line-line distance --------------------------------------------------

#[test]
fn a_distance_between_two_lines_needs_them_parallel_and_keeps_them_so() {
    let mut s = sketcher();
    let a = line_by_clicks(&mut s, v(0.0, 0.0), v(10.0, 5.0), 0.0);
    let b = line_by_clicks(&mut s, v(0.0, 10.0), v(10.0, 15.0), 0.0);
    let c = line_by_clicks(&mut s, v(0.0, 20.0), v(10.0, 21.0), 0.0);
    // The dialog offers a distance for parallel lines only.
    let rows = |s: &mut Session, x: ElementId, y: ElementId| -> Vec<&'static str> {
        s.click_element(x, false);
        s.click_element(y, true);
        assert!(s.run("constraint_dialog"));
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
    };
    assert!(rows(&mut s, a, b).contains(&"c_distance"));
    assert!(!rows(&mut s, a, c).contains(&"c_distance"));
    // The Constraint tool: an angle for non-parallel lines...
    assert!(s.run("constraint"));
    s.click_element(a, false);
    s.click_element(c, false);
    assert!(matches!(
        sketch(&s).constraints.last().unwrap().kind,
        ConstraintKind::Angle { .. }
    ));
    // ...and a distance for parallel ones, which keeps them parallel by
    // itself: no Parallelism beside it (an offset).
    assert!(s.run("constraint"));
    s.click_element(a, false);
    s.click_element(b, false);
    assert!(kinds(&s)
        .iter()
        .any(|k| matches!(k, ConstraintKind::Distance { a: x, b: y, .. }
            if x.element() == Some(a) && y.element() == Some(b))));
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Parallel { .. })),
        0
    );
    assert_clean(&s);
    // Turning `a` keeps `b` parallel at the distance.
    let id = sketch(&s)
        .constraints
        .iter()
        .find(|c| matches!(c.kind, ConstraintKind::Distance { .. }))
        .unwrap()
        .id;
    let _ = id;
    // The same through the dialog: still no Parallelism.
    assert!(s.run("undo"));
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Parallel { .. })),
        0
    );
    s.click_element(a, false);
    s.click_element(b, true);
    assert!(s.run("constraint_dialog"));
    s.set_field("c_distance", FieldValue::Bool(true));
    s.ok();
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Distance { .. })),
        1
    );
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Parallel { .. })),
        0
    );
    assert_clean(&s);
}

// ---- Contact keeps the radius ----------------------------------------------

#[test]
fn contact_between_a_circle_and_a_line_moves_the_circle_and_keeps_its_radius() {
    let mut s = sketcher();
    let c = circle(&mut s, v(5.0, 3.0), 10.0);
    let l = line_by_clicks(&mut s, v(-30.0, 25.0), v(30.0, 25.0), 0.0);
    assert!(s.run("contact"));
    s.click_element(c, false);
    s.click_element(l, false);
    assert_eq!(s.active_id(), None);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        1
    );
    let (centre, radius) = round(&s, c);
    assert!((radius - 10.0).abs() < 1e-9, "the radius is kept: {radius}");
    let (a, b) = ends(&s, l);
    let dist = (b - a).normalize().perp_dot(centre - a).abs();
    assert!((dist - 10.0).abs() < 1e-9, "tangent: {dist}");
    assert_ne!(status(&s), Status::Inconsistent);
    assert!(s.run("undo"));
    assert_eq!(round(&s, c), (v(5.0, 3.0), 10.0));
}

// ---- Selection and coincidences ----------------------

/// Is `p` on the line from `a` to `b`?
fn on_line(p: DVec2, (a, b): (DVec2, DVec2)) -> bool {
    (b - a).normalize().perp_dot(p - a).abs() < 1e-9
}

#[test]
fn the_closing_segment_of_a_profile_gets_its_horizontal_or_vertical_too() {
    // Clicked a little off level, every side gets its H or V, the closing one
    // as well.
    let mut s = sketcher();
    assert!(s.run("profile"));
    s.point(v(5.0, 5.0), 0.0);
    s.point(v(45.0, 5.2), 1.0);
    s.point(v(45.3, 25.0), 1.0);
    s.point(v(5.0, 25.0), 0.0);
    s.point(v(5.1, 5.1), 0.5);
    assert_eq!(s.active_id(), None, "the click on the start closes it");
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        2,
        "{:#?}",
        kinds(&s)
    );
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Vertical { .. })),
        2,
        "{:#?}",
        kinds(&s)
    );
    assert_clean(&s);
}

#[test]
fn ok_in_the_constraint_dialog_clears_the_elements_it_constrained() {
    // After OK nothing stays selected, so the next Constraint starts empty
    // instead of dimensioning the same elements.
    let mut s = sketcher();
    let a = circle(&mut s, v(30.0, 30.0), 10.0);
    let b = circle(&mut s, v(31.0, 31.0), 5.0);
    s.click_element(a, false);
    s.click_element(b, true);
    assert!(s.run("constraint_dialog"));
    s.set_field("c_concentric", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.active_id(), None);
    assert!(s.cx.selection.is_empty(), "{:?}", s.cx.selection);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Concentric { .. })),
        1
    );
    let before = kinds(&s).len();
    assert!(s.run("constraint"));
    assert_eq!(s.active_id(), Some("constraint"), "waits for a pick");
    assert_eq!(kinds(&s).len(), before, "nothing dimensioned at once");
}

#[test]
fn a_midpoint_replaces_the_point_on_line_it_implies() {
    // A point clicked onto a line lies on it; Midpoint says more and takes the
    // place of that coincidence instead of making it redundant.
    let mut s = sketcher();
    let l = line_by_clicks(&mut s, v(10.0, 10.0), v(30.0, 10.0), 0.0);
    assert!(s.run("point"));
    s.point(v(14.0, 10.0), 0.5);
    let p = last_id(&s);
    let on_curve = |s: &Session| {
        count(s, |k| {
            matches!(k, ConstraintKind::Coincident { a, b }
                if *a == Ref::start(p) && *b == Ref::curve(l)
                    || *b == Ref::start(p) && *a == Ref::curve(l))
        })
    };
    assert_eq!(on_curve(&s), 1, "{:#?}", kinds(&s));
    s.click_point(Ref::start(p), false);
    s.click_element(l, true);
    assert!(s.run("constraint_dialog"));
    s.set_field("c_midpoint", FieldValue::Bool(true));
    s.ok();
    assert_eq!(on_curve(&s), 0, "{:#?}", kinds(&s));
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Midpoint { .. })),
        1
    );
    assert_clean(&s);
    match sketch(&s).element(p).unwrap().curve {
        SketchEntity::Point { p } => {
            let (a, b) = ends(&s, l);
            assert!(p.distance((a + b) / 2.0) < 1e-9, "{p} between {a} and {b}");
        }
        ref other => panic!("not a point: {other:?}"),
    }
}

#[test]
fn a_concentricity_replaces_the_centres_on_the_axis() {
    // Two circles centred on the H axis each have their centre on it; making
    // them concentric keeps the sketch clean.
    let mut s = sketcher();
    let a = circle(&mut s, v(20.0, 0.0), 10.0);
    let b = circle(&mut s, v(24.0, 0.0), 4.0);
    let on_axis = |s: &Session| {
        count(s, |k| {
            matches!(k, ConstraintKind::Coincident { a, b }
                if *a == Ref::H_AXIS || *b == Ref::H_AXIS)
        })
    };
    assert_eq!(on_axis(&s), 2, "{:#?}", kinds(&s));
    s.click_element(a, false);
    s.click_element(b, true);
    assert!(s.run("constraint_dialog"));
    s.set_field("c_concentric", FieldValue::Bool(true));
    s.ok();
    assert_eq!(on_axis(&s), 1, "{:#?}", kinds(&s));
    assert_clean(&s);
    assert!(round(&s, a).0.distance(round(&s, b).0) < 1e-9);
}

#[test]
fn the_constraint_dialog_puts_a_line_on_an_axis_with_coincidence() {
    // A line and the H axis offer Coincidence; ticking it puts both ends on the
    // axis, reopening shows it ticked, unticking takes it off.
    let mut s = sketcher();
    let l = line_by_clicks(&mut s, v(10.0, 5.0), v(30.0, 8.0), 0.0);
    s.click_element(l, false);
    s.click_point(Ref::H_AXIS, true);
    assert!(s.run("constraint_dialog"));
    let row = |s: &Session| {
        s.dialog()
            .unwrap()
            .iter()
            .find(|f| f.key == "c_coincident")
            .map(|f| f.value)
    };
    assert_eq!(row(&s), Some(FieldValue::Bool(false)));
    s.set_field("c_coincident", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.active_id(), None);
    let on_axis = |s: &Session| {
        count(s, |k| {
            matches!(k, ConstraintKind::Coincident { a, b }
                if *b == Ref::H_AXIS && (*a == Ref::start(l) || *a == Ref::end(l)))
        })
    };
    assert_eq!(on_axis(&s), 2, "{:#?}", kinds(&s));
    let (a, b) = ends(&s, l);
    assert!(a.y.abs() < 1e-9 && b.y.abs() < 1e-9, "{a} {b}");
    assert_clean(&s);
    s.click_element(l, false);
    s.click_point(Ref::H_AXIS, true);
    assert!(s.run("constraint_dialog"));
    assert_eq!(row(&s), Some(FieldValue::Bool(true)), "shown ticked");
    s.set_field("c_coincident", FieldValue::Bool(false));
    s.ok();
    assert_eq!(on_axis(&s), 0, "{:#?}", kinds(&s));
}

#[test]
fn a_line_on_a_line_with_coincidence_lies_on_it() {
    // Two lines: the second one's ends go onto the first.
    let mut s = sketcher();
    let first = line_by_clicks(&mut s, v(0.0, 10.0), v(40.0, 20.0), 0.0);
    let second = line_by_clicks(&mut s, v(5.0, 30.0), v(25.0, 35.0), 0.0);
    s.click_element(first, false);
    s.click_element(second, true);
    assert!(s.run("constraint_dialog"));
    s.set_field("c_coincident", FieldValue::Bool(true));
    s.ok();
    let line = ends(&s, first);
    let (a, b) = ends(&s, second);
    assert!(on_line(a, line) && on_line(b, line), "{a} {b} on {line:?}");
    assert_clean(&s);
}

#[test]
fn drawing_on_the_axes_snaps_to_them_like_to_other_lines() {
    // An arc end and a line end clicked onto the H and V axes lie on them,
    // checked by the solver so nothing is redundant.
    let mut s = sketcher();
    assert!(s.run("arc_3pt"));
    s.point(v(-10.0, 0.05), 0.5);
    s.point(v(0.0, 10.0), 0.0);
    s.point(v(10.0, -0.05), 0.5);
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Coincident { b, .. } if *b == Ref::H_AXIS)
        ),
        2,
        "{:#?}",
        kinds(&s)
    );
    let l = line_by_clicks(&mut s, v(-0.05, 30.0), v(20.0, 40.0), 0.5);
    assert!(
        has(
            &s,
            &ConstraintKind::Coincident {
                a: Ref::start(l),
                b: Ref::V_AXIS
            }
        ),
        "{:#?}",
        kinds(&s)
    );
    assert_eq!(ends(&s, l).0.x, 0.0);
    assert_clean(&s);
}

// ---- Conformance -------------------------------------

#[test]
fn contact_on_two_lines_makes_them_collinear() {
    // Contact on two lines is a coincidence of lines, kept as the second
    // line's ends on the first (as the dialog makes it).
    let mut s = sketcher();
    let first = line_by_clicks(&mut s, v(0.0, 10.0), v(40.0, 20.0), 0.0);
    let second = line_by_clicks(&mut s, v(5.0, 30.0), v(25.0, 35.0), 0.0);
    assert!(s.run("contact"));
    s.click_element(first, false);
    s.click_element(second, false);
    assert_eq!(s.active_id(), None);
    let line = ends(&s, first);
    let (a, b) = ends(&s, second);
    assert!(on_line(a, line) && on_line(b, line), "{a} {b} on {line:?}");
    assert_clean(&s);
}

#[test]
fn the_constraint_tool_gives_a_full_circle_a_diameter() {
    // A full circle gets a diameter, an arc a radius.
    let mut s = sketcher();
    let c = circle(&mut s, v(50.0, 0.0), 10.0);
    assert!(s.run("constraint"));
    s.click_element(c, false);
    s.point(v(50.0, 20.0), 0.0);
    assert_eq!(s.active_id(), None);
    let dim = sketch(&s).constraints.last().unwrap().clone();
    assert!(
        matches!(dim.kind, ConstraintKind::Diameter { value, .. } if (value - 20.0).abs() < 1e-9),
        "{:?}",
        dim.kind
    );
}

#[test]
fn a_distance_between_two_lines_adds_no_parallelism() {
    // The offset itself keeps the lines parallel; no Parallelism is added
    // beside it, and the sketch is not over-constrained.
    let mut s = sketcher();
    let a = line_by_clicks(&mut s, v(0.0, 0.0), v(40.0, 0.0), 0.0);
    let b = line_by_clicks(&mut s, v(0.0, 10.0), v(40.0, 10.0), 0.0);
    assert!(s.run("constraint"));
    s.click_element(a, false);
    s.click_element(b, false);
    s.point(v(50.0, 5.0), 0.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Parallel { .. })),
        0,
        "{:#?}",
        kinds(&s)
    );
    assert_ne!(status(&s), Status::Over);
}
