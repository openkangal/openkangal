// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Sketcher and the values sketches show and take. One convention for angle
//! dimensions everywhere, driven like a user.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::params::{ParamError, ParamKind, ParamRef};
use crate::session::Session;
use crate::sketch::{ConstraintId, ConstraintKind, ElementId, Ref, Sketch, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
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

fn sketcher() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
    s
}

fn sketch_of(s: &Session, id: FeatureId) -> &Sketch {
    s.cx.doc.sketch(id).unwrap()
}

fn line_dir(sk: &Sketch, id: ElementId) -> DVec2 {
    match sk.element(id).unwrap().curve {
        SketchEntity::Line { a, b } => (b - a).normalize(),
        ref c => panic!("not a line: {c:?}"),
    }
}

/// The angle of a line from the H axis, degrees in (-180, 180].
fn heading(sk: &Sketch, id: ElementId) -> f64 {
    line_dir(sk, id).to_angle().to_degrees()
}

/// A sketch on xy with one line drawn at `deg` from the H axis and an angle
/// dimension between the line and the H axis made in the Constraint dialog,
/// picked in the order `line_first` says; the sketch is left. Returns the
/// sketch, the line and the dimension.
fn angled_line(deg: f64, line_first: bool) -> (Session, FeatureId, ElementId, ConstraintId) {
    let mut s = sketcher();
    let sketch = s.cx.active_sketch.unwrap();
    let a = v(10.0, 5.0);
    let b = a + DVec2::from_angle(deg.to_radians()) * 30.0;
    assert!(s.run("line"));
    s.point(a, 0.0);
    s.point(b, 0.0);
    let line = sketch_of(&s, sketch).elements.last().unwrap().id;
    s.click_empty();
    assert!(s.run("constraint_dialog"));
    if line_first {
        s.click_point(Ref::curve(line), false);
        s.click_point(Ref::H_AXIS, false);
    } else {
        s.click_point(Ref::H_AXIS, false);
        s.click_point(Ref::curve(line), false);
    }
    s.set_field("c_angle", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.active_id(), None);
    let c = sketch_of(&s, sketch).constraints.last().unwrap().clone();
    assert!(matches!(c.kind, ConstraintKind::Angle { .. }), "{c:?}");
    assert!(s.run("exit_sketch"));
    (s, sketch, line, c.id)
}

fn dim(sketch: FeatureId, c: ConstraintId) -> ParamRef {
    ParamRef::feature(sketch, crate::params::fields::dimension_path(c))
}

fn stored(s: &Session, sketch: FeatureId, c: ConstraintId) -> f64 {
    sketch_of(s, sketch)
        .constraint(c)
        .unwrap()
        .kind
        .value()
        .unwrap()
}

// ---- One convention for angle dimensions -------------------------------------

#[test]
fn an_angle_dimension_reads_the_same_positive_value_everywhere() {
    // Line.1 at +15 deg and at -15 deg, picked line first and axis first: the
    // four ways the dimension can be made.
    for deg in [15.0, -15.0, 165.0, -164.9] {
        for line_first in [true, false] {
            let (s, sketch, line, c) = angled_line(deg, line_first);
            let value = stored(&s, sketch, c);
            assert!(value >= 0.0, "{deg} {line_first}: stored {value}");
            // The constraint list, the parameter and the label all read the
            // stored value, and it is the angle the geometry has, measured
            // in the sense the constraint records (from `a` to `b`).
            let (p, kind) = s.cx.doc.param_value(&dim(sketch, c)).unwrap();
            assert_eq!(kind, ParamKind::Angle);
            assert_eq!(p, value, "{deg} {line_first}");
            let sk = sketch_of(&s, sketch);
            let measured = crate::constrain::measure(sk, &sk.constraint(c).unwrap().kind).unwrap();
            assert!((measured - value).abs() < 1e-9, "{deg} {line_first}");
            let acute = deg.abs().min(180.0 - deg.abs());
            let shown = value.to_degrees();
            assert!(
                (shown - acute).abs() < 1e-6 || (shown - (180.0 - acute)).abs() < 1e-6,
                "{deg} {line_first}: {shown}"
            );
            assert!((heading(sketch_of(&s, sketch), line) - deg).abs() < 1e-6);
        }
    }
}

#[test]
fn a_formula_equal_to_the_shown_angle_moves_nothing() {
    // The jaw line drawn at +15 deg, the formula set to the value the parameter
    // shows: it must not mirror to -15 deg.
    for line_first in [true, false] {
        let (mut s, sketch, line, c) = angled_line(15.0, line_first);
        let target = dim(sketch, c);
        let shown = s.cx.doc.param_value(&target).unwrap().0;
        assert!((shown.to_degrees() - 15.0).abs() < 1e-6);
        s.add_parameter(ParamKind::Angle, Some("Ja"), Some("15deg"))
            .unwrap();
        s.set_formula(&target, "Ja").unwrap();
        assert!((heading(sketch_of(&s, sketch), line) - 15.0).abs() < 1e-6);
        // Ja edits keep the side, through 0 (where a sign is lost) and back.
        let ja = ParamRef::User(s.param_id("Ja").unwrap());
        for (typed, expect) in [("20", 20.0), ("0", 0.0), ("15", 15.0), ("0.5", 0.5)] {
            s.set_parameter(&ja, typed).unwrap();
            let h = heading(sketch_of(&s, sketch), line);
            assert!((h - expect).abs() < 1e-6, "Ja {typed}: line at {h}");
            assert!(stored(&s, sketch, c) >= 0.0);
        }
    }
}

#[test]
fn setting_the_shown_value_of_any_sketch_dimension_moves_nothing() {
    // The class: every dimension of a sketch given back the value its
    // parameter shows leaves every element where it is.
    let mut s = sketcher();
    let sketch = s.cx.active_sketch.unwrap();
    assert!(s.run("line"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(40.0, 12.0), 0.0);
    assert!(s.run("circle"));
    s.point(v(60.0, 30.0), 0.0);
    s.point(v(68.0, 30.0), 0.0);
    let ids: Vec<ElementId> = sketch_of(&s, sketch)
        .elements
        .iter()
        .map(|e| e.id)
        .collect();
    for (picks, key) in [
        (vec![Ref::curve(ids[0])], "c_length"),
        (vec![Ref::curve(ids[0]), Ref::H_AXIS], "c_angle"),
        (vec![Ref::curve(ids[0]), Ref::V_AXIS], "c_angle"),
        (vec![Ref::curve(ids[1])], "c_radius"),
        (vec![Ref::center(ids[1]), Ref::curve(ids[0])], "c_distance"),
    ] {
        s.click_empty();
        assert!(s.run("constraint_dialog"));
        for (k, r) in picks.iter().enumerate() {
            s.click_point(*r, k > 0);
        }
        s.set_field(key, FieldValue::Bool(true));
        // The second angle repeats the first: kept as a size nonetheless.
        stay_a_size(&mut s);
        s.ok();
        assert_eq!(s.active_id(), None, "{key}");
    }
    assert!(s.run("exit_sketch"));
    let before = sketch_of(&s, sketch).elements.clone();
    for p in crate::params::fields::dimension_params(sketch_of(&s, sketch)) {
        let target = ParamRef::feature(sketch, p.path.clone());
        let (shown, _) = s.cx.doc.param_value(&target).unwrap();
        s.set_parameter_value(&target, shown).unwrap();
        s.set_formula(
            &target,
            &crate::command::number_text(
                if p.kind == ParamKind::Angle {
                    shown.to_degrees()
                } else {
                    shown
                },
                12,
            ),
        )
        .unwrap();
        for (e, b) in sketch_of(&s, sketch).elements.iter().zip(&before) {
            for (p, q) in e.points().iter().zip(b.points()) {
                assert!(
                    p.1.distance(q.1) < 1e-6,
                    "{:?} moved {:?} -> {:?}",
                    p.0,
                    q.1,
                    p.1
                );
            }
        }
    }
}

#[test]
fn a_negative_angle_is_refused_with_an_angle_message() {
    let (mut s, sketch, line, c) = angled_line(15.0, true);
    let target = dim(sketch, c);
    s.add_parameter(ParamKind::Angle, Some("Ja"), Some("15deg"))
        .unwrap();
    for formula in ["-Ja", "0deg-Ja", "-15deg"] {
        let err = s.set_formula(&target, formula).unwrap_err();
        let text = err.text(crate::i18n::Lang::En);
        assert!(text.contains("-15 deg"), "{formula}: {text}");
        assert!(text.contains("angle"), "{formula}: {text}");
        assert!(!text.contains("count"), "{formula}: {text}");
        assert!(!text.contains("0.26"), "no radians: {text}");
    }
    let err = s.set_parameter(&target, "-15").unwrap_err();
    assert!(matches!(err, ParamError::Negative(..)), "{err:?}");
    assert!(err.text(crate::i18n::Lang::En).contains("-15 deg"));
    assert!((heading(sketch_of(&s, sketch), line) - 15.0).abs() < 1e-6);
    // The other way round is 360 minus the angle, as the message says.
    s.set_parameter(&target, "345").unwrap();
    assert!((heading(sketch_of(&s, sketch), line) + 15.0).abs() < 1e-6);
    assert!((stored(&s, sketch, c).to_degrees() - 345.0).abs() < 1e-9);
}

/// A whole part: a parallelogram plate whose slanted
/// side makes an angle dimension with its base, driven by the user
/// parameter `Ja`, padded 5.
pub(crate) fn whole_part() -> Session {
    let mut s = sketcher();
    let sketch = s.cx.active_sketch.unwrap();
    let top = DVec2::from_angle(60f64.to_radians()) * 20.0;
    assert!(s.run("profile"));
    for p in [
        v(0.0, 0.0),
        v(40.0, 0.0),
        v(40.0, 0.0) + top,
        top,
        v(0.0, 0.0),
    ] {
        s.point(p, 0.0);
    }
    s.click_empty();
    let ids: Vec<ElementId> = sketch_of(&s, sketch)
        .elements
        .iter()
        .map(|e| e.id)
        .collect();
    assert!(s.run("constraint_dialog"));
    s.click_point(Ref::curve(ids[1]), false);
    s.click_point(Ref::curve(ids[0]), true);
    s.set_field("c_angle", FieldValue::Bool(true));
    s.ok();
    let c = sketch_of(&s, sketch).constraints.last().unwrap().id;
    assert!(s.run("exit_sketch"));
    s.add_parameter(ParamKind::Angle, Some("Ja"), Some("60deg"))
        .unwrap();
    s.set_formula(&dim(sketch, c), "Ja").unwrap();
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.cx.build.errors, vec![]);
    s
}

#[test]
fn a_saved_part_keeps_its_positive_angle() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let sk = sketch_of(&s, id_of(&s, "Sketch.1"));
    let angle = sk
        .constraints
        .iter()
        .find_map(|c| match c.kind {
            ConstraintKind::Angle { value, .. } => Some(value),
            _ => None,
        })
        .unwrap();
    assert!((angle.to_degrees() - 60.0).abs() < 1e-9 || (angle.to_degrees() - 120.0).abs() < 1e-9);
    let volume: f64 = s.cx.build.shapes.iter().map(|b| b.mesh.volume()).sum();
    assert!((volume - 40.0 * 20.0 * 60f64.to_radians().sin() * 5.0).abs() < 1e-6);
}

// ---- Profile: tangency at smooth joins, SmartPick within the snapping distance ------------------------------

fn active(s: &Session) -> &Sketch {
    sketch_of(s, s.cx.active_sketch.unwrap())
}

fn count(s: &Session, f: impl Fn(&ConstraintKind) -> bool) -> usize {
    active(s).constraints.iter().filter(|c| f(&c.kind)).count()
}

fn tangents(s: &Session) -> usize {
    count(s, |k| matches!(k, ConstraintKind::Tangent { .. }))
}

/// (horizontal, vertical) constraint counts.
fn levels(s: &Session) -> (usize, usize) {
    (
        count(s, |k| matches!(k, ConstraintKind::Horizontal { .. })),
        count(s, |k| matches!(k, ConstraintKind::Vertical { .. })),
    )
}

fn type_point(s: &mut Session, (x, y): (f64, f64)) {
    s.set_live("lf_h", Some(FieldValue::Length(x)));
    s.set_live("lf_v", Some(FieldValue::Length(y)));
}

fn curve(s: &Session, i: usize) -> SketchEntity {
    active(s).elements[i].curve.clone()
}

fn arc_centre_radius(s: &Session, i: usize) -> (DVec2, f64) {
    match curve(s, i) {
        SketchEntity::Arc { center, start, .. } => (center, center.distance(start)),
        c => panic!("not an arc: {c:?}"),
    }
}

/// The distance from `p` to the line through element `i`.
fn off_line(s: &Session, i: usize, p: DVec2) -> f64 {
    match curve(s, i) {
        SketchEntity::Line { a, b } => (b - a).normalize().perp_dot(p - a).abs(),
        c => panic!("not a line: {c:?}"),
    }
}

fn status(s: &mut Session) -> kangal_solve::Status {
    s.run("sketch_status");
    s.cancel();
    s.sketch_solved.as_ref().unwrap().status
}

/// A line, a tangent arc, then a line clicked at `next` (1 mm snapping
/// distance, as a click in the 3D view gives).
fn line_arc_line(next: DVec2) -> Session {
    let mut s = sketcher();
    assert!(s.run("profile"));
    s.point(v(5.0, 5.0), 1.0);
    s.point(v(35.0, 5.3), 1.0);
    assert!(s.run("profile_tangent_arc"));
    s.point(v(35.0, 15.0), 1.0);
    s.point(next, 1.0);
    s.double_click();
    assert_eq!(s.active_id(), None);
    s
}

#[test]
fn a_line_clicked_along_the_end_of_an_arc_is_held_tangent() {
    // Clicked a little off the arc's end direction, the line goes along it and
    // keeps it through a later dimension edit.
    let mut s = line_arc_line(v(5.0, 15.4));
    assert_eq!(active(&s).elements.len(), 3);
    assert_eq!(tangents(&s), 2);
    let (c, r) = arc_centre_radius(&s, 1);
    assert!((off_line(&s, 2, c) - r).abs() < 1e-9);
    let (arc, first) = (active(&s).elements[1].id, active(&s).elements[0].id);
    let sketch = s.cx.active_sketch.unwrap();
    {
        let sk = s.cx.doc.sketch_mut(sketch).unwrap();
        sk.constrain(ConstraintKind::Radius {
            circle: Ref::curve(arc),
            value: 8.0,
        });
        sk.constrain(ConstraintKind::Length {
            line: Ref::curve(first),
            value: 40.0,
        });
    }
    assert_ne!(status(&mut s), kangal_solve::Status::Over);
    let (c, r) = arc_centre_radius(&s, 1);
    assert!((r - 8.0).abs() < 1e-9, "{r}");
    assert!((off_line(&s, 2, c) - 8.0).abs() < 1e-9, "still tangent");
    assert!((off_line(&s, 0, c) - 8.0).abs() < 1e-9);
}

#[test]
fn a_line_leaving_an_arc_at_a_corner_is_not_tangent() {
    // Siblings: clicked clearly off the end direction (a corner), or
    // farther off it than the snapping distance, the line stays where it
    // was clicked and only the tangent arc is tangent.
    for next in [v(5.0, 30.0), v(5.0, 17.0)] {
        let s = line_arc_line(next);
        assert_eq!(tangents(&s), 1, "{next}");
        match curve(&s, 2) {
            SketchEntity::Line { b, .. } => assert!(b.distance(next) < 1e-9),
            c => panic!("{c:?}"),
        }
    }
}

#[test]
fn a_typed_line_along_the_end_of_an_arc_is_tangent_only_when_exact() {
    let mut s = sketcher();
    assert!(s.run("profile"));
    for p in [(5.0, 5.0), (35.0, 5.0)] {
        type_point(&mut s, p);
    }
    assert!(s.run("profile_tangent_arc"));
    type_point(&mut s, (35.0, 15.0));
    type_point(&mut s, (5.0, 15.0));
    assert!(s.run("profile_tangent_arc"));
    type_point(&mut s, (5.0, 25.0));
    // A typed point a little off is kept as typed: no tangency there.
    type_point(&mut s, (35.0, 25.5));
    s.double_click();
    assert_eq!(active(&s).elements.len(), 5);
    assert_eq!(tangents(&s), 3, "line-arc, arc-line, line-arc");
    match curve(&s, 4) {
        SketchEntity::Line { b, .. } => assert!(b.distance(v(35.0, 25.5)) < 1e-9),
        c => panic!("{c:?}"),
    }
}

#[test]
fn a_tangent_arc_started_from_an_arc_is_tangent_to_it() {
    // An S of two arcs.
    let mut s = sketcher();
    assert!(s.run("profile"));
    s.point(v(5.0, 5.0), 1.0);
    s.point(v(35.0, 5.0), 1.0);
    assert!(s.run("profile_tangent_arc"));
    s.point(v(35.0, 15.0), 1.0);
    assert!(s.run("profile_tangent_arc"));
    s.point(v(35.0, 25.0), 1.0);
    s.double_click();
    assert_eq!(active(&s).elements.len(), 3);
    assert_eq!(tangents(&s), 2);
    let (c, r) = arc_centre_radius(&s, 2);
    assert!(
        c.distance(v(35.0, 20.0)) < 1e-9 && (r - 5.0).abs() < 1e-9,
        "{c} {r}"
    );
    assert_ne!(status(&mut s), kangal_solve::Status::Over);
}

#[test]
fn a_three_point_arc_leaving_smoothly_is_tangent() {
    // The arc through (40, 10) to (35, 15) leaves (35, 5) along the line.
    for (through, expected) in [(v(40.0, 10.0), 1), (v(38.0, 2.0), 0)] {
        let mut s = sketcher();
        assert!(s.run("profile"));
        s.point(v(5.0, 5.0), 1.0);
        s.point(v(35.0, 5.0), 1.0);
        assert!(s.run("profile_arc_3pt"));
        s.point(through, 1.0);
        s.point(v(35.0, 15.0), 1.0);
        s.double_click();
        assert_eq!(active(&s).elements.len(), 2);
        assert_eq!(tangents(&s), expected, "{through}");
    }
}

#[test]
fn the_closing_join_of_a_profile_is_tangent_where_it_is_smooth() {
    // A D shape that starts with a three point arc and closes with a line
    // arriving along the arc's start direction.
    let mut s = sketcher();
    assert!(s.run("profile"));
    assert!(s.run("profile_arc_3pt"));
    s.point(v(10.0, 15.0), 1.0);
    s.point(v(5.0, 10.0), 1.0);
    s.point(v(10.0, 5.0), 1.0);
    s.point(v(30.0, 5.0), 1.0);
    s.point(v(30.0, 15.0), 1.0);
    s.point(v(10.0, 15.0), 1.0);
    assert_eq!(s.active_id(), None, "closing ends the profile");
    assert_eq!(active(&s).elements.len(), 4);
    assert_eq!(tangents(&s), 2, "the arc's end and the closing join");
    assert_eq!(levels(&s), (2, 1));
    assert_ne!(status(&mut s), kangal_solve::Status::Over);
    // Sibling: closing at a corner adds no tangency there.
    let mut s = sketcher();
    assert!(s.run("profile"));
    assert!(s.run("profile_arc_3pt"));
    s.point(v(10.0, 15.0), 1.0);
    s.point(v(5.0, 10.0), 1.0);
    s.point(v(10.0, 5.0), 1.0);
    s.point(v(30.0, 5.0), 1.0);
    s.point(v(30.0, 25.0), 1.0);
    s.point(v(10.0, 15.0), 1.0);
    assert_eq!(s.active_id(), None);
    assert_eq!(tangents(&s), 1, "only the arc's end");
}

#[test]
fn a_typed_line_two_degrees_off_level_stays_as_typed() {
    // Typed coordinates that do not line up are never straightened, with the
    // Line tool and with Profile.
    let rise = 35.0 * 1.6f64.to_radians().tan();
    for tool in ["line", "profile"] {
        let mut s = sketcher();
        assert!(s.run(tool));
        type_point(&mut s, (5.0, 5.0));
        type_point(&mut s, (40.0, 5.0 + rise));
        if tool == "profile" {
            s.double_click();
        }
        assert_eq!(levels(&s), (0, 0), "{tool}");
        match curve(&s, 0) {
            SketchEntity::Line { b, .. } => assert!(b.distance(v(40.0, 5.0 + rise)) < 1e-9),
            c => panic!("{c:?}"),
        }
    }
}

#[test]
fn smartpick_straightens_a_click_only_within_the_snapping_distance() {
    // A click 1.6 degrees off over 35 mm is about 1 mm off level: straightened
    // with a 1.5 mm snapping distance (zoomed out), not with 0.5 mm (zoomed
    // in). A click within 0.5 mm of level is straightened either way.
    for tool in ["line", "profile"] {
        let rise = 35.0 * 1.6f64.to_radians().tan();
        for (y, tol, level) in [
            (5.0 + rise, 1.5, 1),
            (5.0 + rise, 0.5, 0),
            (5.3, 0.5, 1),
            (5.3, 0.0, 0),
        ] {
            let mut s = sketcher();
            assert!(s.run(tool));
            s.point(v(5.0, 5.0), tol);
            s.point(v(40.0, y), tol);
            if tool == "profile" {
                s.double_click();
            }
            assert_eq!(levels(&s).0, level, "{tool} {y} {tol}");
        }
    }
}

// ---- A profile that crosses itself is refused by the crossing --------

/// A closed polyline drawn with Profile, closing on its first point.
fn closed_polyline(s: &mut Session, points: &[(f64, f64)]) {
    assert!(s.run("profile"));
    for &(x, y) in points.iter().chain(&points[..1]) {
        s.point(v(x, y), 0.0);
    }
    assert_eq!(s.active_id(), None, "closed");
}

fn pad_failure(s: &mut Session) -> (Option<&'static str>, Option<String>) {
    let sketch = s.cx.active_sketch.unwrap();
    assert!(s.run("exit_sketch"));
    let analysis = crate::sketch_analysis::analyse(sketch_of(s, sketch));
    assert!(!analysis.usable(), "a crossing profile is not usable");
    assert!(s.run("pad"));
    let state = s
        .dialog()
        .unwrap()
        .iter()
        .find(|f| f.key == "f_sketch_state")
        .map(|f| f.value);
    assert_eq!(state, Some(FieldValue::Info("sketch_crosses")));
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    let error = s.error;
    s.cancel();
    let failure = crate::sketch_analysis::crossing(sketch_of(s, sketch))
        .map(|f| f.text(crate::i18n::Lang::En));
    (error, failure)
}

#[test]
fn a_profile_that_crosses_itself_is_refused_by_where_it_crosses() {
    // A closed outline whose fourth side dips under the first (the shape
    // an offset turned inside out leaves), and a bow tie: Pad names the
    // crossing instead of building an invalid solid or saying there is no
    // closed profile.
    for points in [
        &[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 10.0),
            (10.0, -4.0),
            (0.0, 10.0),
        ][..],
        &[(0.0, 0.0), (20.0, 10.0), (20.0, 0.0), (0.0, 10.0)][..],
    ] {
        let mut s = sketcher();
        closed_polyline(&mut s, points);
        let (error, failure) = pad_failure(&mut s);
        assert_eq!(error, Some("err_profile_crosses"), "{points:?}");
        let text = failure.unwrap();
        assert!(
            text.starts_with("The profile crosses itself (element "),
            "{text}"
        );
        assert!(text.contains(" at "), "{text}");
    }
    // Two separate closed profiles that do not cross still pad.
    let mut s = sketcher();
    closed_polyline(
        &mut s,
        &[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)],
    );
    assert!(crate::sketch_analysis::crossing(active(&s)).is_none());
}

// ---- Corner and Chamfer keep what held the corner --------------

fn centered_rectangle() -> Session {
    let mut s = sketcher();
    assert!(s.run("rectangle_centered"));
    s.point(v(0.1, 0.1), 0.5);
    s.set_live("lf_width", Some(FieldValue::Length(40.0)));
    s.set_live("lf_height", Some(FieldValue::Length(20.0)));
    assert_eq!(s.active_id(), None);
    assert_eq!(dof(&mut s), (kangal_solve::Status::Iso, 0));
    s
}

fn dof(s: &mut Session) -> (kangal_solve::Status, usize) {
    s.run("sketch_status");
    s.cancel();
    let solved = s.sketch_solved.as_ref().unwrap();
    (solved.status, solved.dof)
}

/// Rounds (or bevels) the corner of the rectangle where sides `i` and `j`
/// meet, with a typed size.
fn round_corner(s: &mut Session, i: usize, j: usize, chamfer: bool, size: f64) {
    let (a, b) = (active(s).elements[i].id, active(s).elements[j].id);
    assert!(s.run(if chamfer { "chamfer" } else { "corner" }));
    s.click_element(a, false);
    s.click_element(b, false);
    if chamfer {
        s.set_live("lf_length", Some(FieldValue::Length(size)));
        s.set_live(
            "lf_angle",
            Some(FieldValue::Angle(std::f64::consts::FRAC_PI_4)),
        );
    } else {
        s.set_live("lf_radius", Some(FieldValue::Length(size)));
    }
    assert_eq!(s.active_id(), None, "the size finishes it");
    assert_eq!(s.error, None);
}

#[test]
fn corners_on_a_centered_rectangle_keep_its_centre() {
    // R8 on all four corners. The centre is held by the sides (symmetry.md), so
    // only the centre point is there.
    rounded_and_widened(centered_rectangle(), 1);
}

#[test]
fn corners_on_a_rectangle_with_a_diagonal_keep_the_diagonal() {
    // The same with a construction diagonal: its ends stay on construction
    // points at the old corners.
    let mut s = centered_rectangle();
    let corner = |i: usize| Ref::start(active(&s).elements[i].id);
    let ends = [corner(0), corner(2)];
    let sketch = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    let [a, b] = ends.map(|r| sk.point(&r).unwrap());
    let diagonal = sk.add(SketchEntity::Line { a, b });
    sk.set_role(diagonal, crate::sketch::ElementRole::Construction);
    for (own, at) in [Ref::start(diagonal), Ref::end(diagonal)]
        .into_iter()
        .zip(ends)
    {
        sk.constrain(ConstraintKind::Coincident { a: own, b: at });
    }
    assert_eq!(dof(&mut s), (kangal_solve::Status::Iso, 0));
    // The centre point and the two diagonal corners (the other two held
    // nothing but each other).
    rounded_and_widened(s, 3);
}

/// Rounds the four corners of a centred rectangle, which leaves it fully
/// defined with `expected` point elements, and centred when it gets wider.
fn rounded_and_widened(mut s: Session, expected: usize) {
    for (i, j) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
        round_corner(&mut s, i, j, false, 8.0);
    }
    let sk = active(&s);
    let points = sk
        .elements
        .iter()
        .filter(|e| matches!(e.curve, SketchEntity::Point { .. }))
        .count();
    assert_eq!(points, expected, "{:#?}", sk.elements);
    assert_eq!(dof(&mut s), (kangal_solve::Status::Iso, 0));
    // A width edit keeps it centred.
    let sketch = s.cx.active_sketch.unwrap();
    let width = active(&s)
        .constraints
        .iter()
        .find(|c| matches!(c.kind, ConstraintKind::Length { .. }))
        .unwrap()
        .id;
    s.edit_constraint(width);
    let shown = match s
        .dialog()
        .unwrap()
        .iter()
        .find(|f| f.key == "f_value")
        .unwrap()
        .value
    {
        FieldValue::Length(v) => v,
        ref other => panic!("{other:?}"),
    };
    s.set_field("f_value", FieldValue::Length(shown + 10.0));
    s.ok();
    assert_eq!(s.error, None);
    let sk = sketch_of(&s, sketch);
    let (mut min, mut max) = (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN));
    for e in &sk.elements {
        if e.role == crate::sketch::ElementRole::Standard {
            if let SketchEntity::Line { a, b } = e.curve {
                min = min.min(a).min(b);
                max = max.max(a).max(b);
            }
        }
    }
    assert!((min + max).length() < 1e-9, "centred: {min} {max}");
    assert_eq!(dof(&mut s), (kangal_solve::Status::Iso, 0));
}

#[test]
fn a_chamfer_keeps_a_dimension_to_the_corner_and_a_lone_corner_adds_nothing() {
    // The chamfer sibling, on a diagonal corner of the centred rectangle.
    let mut s = centered_rectangle();
    round_corner(&mut s, 0, 1, true, 4.0);
    assert_eq!(dof(&mut s), (kangal_solve::Status::Iso, 0));
    // A plain corner held by nothing else gets no extra point.
    let mut s = centered_rectangle();
    let before = active(&s).elements.len();
    // The corner of sides 1 and 2 is not on the diagonal.
    let diagonal_corner = |s: &Session, i: usize, j: usize| {
        let (a, b) = (active(s).elements[i].id, active(s).elements[j].id);
        active(s).constraints.iter().any(|c| {
            matches!(c.kind, ConstraintKind::Coincident { a: x, b: y }
                if (x.element() == Some(a) || x.element() == Some(b))
                    != (y.element() == Some(a) || y.element() == Some(b)))
        })
    };
    let (i, j) = if diagonal_corner(&s, 1, 2) {
        (2, 3)
    } else {
        (1, 2)
    };
    round_corner(&mut s, i, j, false, 5.0);
    assert_eq!(active(&s).elements.len(), before + 1, "only the arc");
    assert_eq!(dof(&mut s), (kangal_solve::Status::Iso, 0));
}

// ---- Redundancy names the extra constraint, not the set -------

/// Ticks `key` in the Constraint dialog for the elements `refs`.
fn dialog_constraint(s: &mut Session, refs: &[Ref], key: &str) {
    assert!(s.run("constraint_dialog"));
    for r in refs {
        s.click_point(*r, false);
    }
    s.set_field(key, FieldValue::Bool(true));
    stay_a_size(s);
    s.ok();
    assert_eq!(s.active_id(), None, "{:?}", s.error);
}

/// A size too many stays one instead of being made read-only.
fn stay_a_size(s: &mut Session) {
    let options = &[];
    let selected = 1;
    s.set_field(
        "constraint_surplus",
        FieldValue::Choice { options, selected },
    );
}

#[test]
fn only_the_constraint_that_repeats_the_others_is_flagged_redundant() {
    // A rectangle with its width and height, then the length of the side
    // opposite the width: that one is over, not the sides' horizontals,
    // verticals and the width it repeats.
    let mut s = sketcher();
    let r = super::modify_tests::rectangle(&mut s, 40.0, 20.0);
    assert_eq!(dof(&mut s), (kangal_solve::Status::Iso, 0));
    let before: Vec<ConstraintId> = active(&s).constraints.iter().map(|c| c.id).collect();
    dialog_constraint(&mut s, &[Ref::curve(r[2])], "c_length");
    let extra = active(&s)
        .constraints
        .iter()
        .find(|c| !before.contains(&c.id))
        .expect("the length is added")
        .id;
    assert_eq!(dof(&mut s).0, kangal_solve::Status::Over);
    assert_eq!(s.sketch_solved.as_ref().unwrap().redundant, vec![extra]);
    // A circle with its typed radius, then a diameter that repeats it: only the
    // diameter is flagged.
    let mut s = sketcher();
    assert!(s.run("circle"));
    s.point(v(30.0, 30.0), 0.0);
    s.set_live("lf_radius", Some(FieldValue::Length(10.0)));
    let circle = active(&s).elements.last().unwrap().id;
    dialog_constraint(&mut s, &[Ref::curve(circle)], "c_diameter");
    let diameter = active(&s).constraints.last().unwrap().id;
    let solved = s.sketch_solved.as_ref().unwrap();
    assert_eq!(solved.status, kangal_solve::Status::Over);
    assert_eq!(solved.redundant, vec![diameter]);
}

// ---- Constraint dialog: three items, circles ---------

fn offered(s: &Session) -> Vec<&'static str> {
    s.dialog()
        .unwrap()
        .iter()
        .filter(|f| f.key.starts_with("c_"))
        .map(|f| f.key)
        .collect()
}

fn draw_line(s: &mut Session, a: (f64, f64), b: (f64, f64)) -> ElementId {
    assert!(s.run("line"));
    s.point(v(a.0, a.1), 0.0);
    s.point(v(b.0, b.1), 0.0);
    active(s).elements.last().unwrap().id
}

#[test]
fn two_lines_and_an_axis_are_made_symmetric_in_the_dialog() {
    // Line.1, Line.3 and the H axis. Symmetry is offered (and no Angle between
    // the first line and the axis); the lines become mirror images, each end
    // with the one nearest its image.
    let mut s = sketcher();
    let l1 = draw_line(&mut s, (5.0, 4.0), (25.0, 9.0));
    let l3 = draw_line(&mut s, (26.0, -10.0), (6.0, -3.0));
    assert!(s.run("constraint_dialog"));
    s.click_point(Ref::curve(l1), false);
    s.click_point(Ref::curve(l3), false);
    assert!(offered(&s).contains(&"c_angle"));
    s.click_point(Ref::H_AXIS, false);
    assert_eq!(offered(&s), ["c_symmetric"]);
    s.set_field("c_symmetric", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.active_id(), None);
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Symmetric { .. })),
        1
    );
    let ends = |id| match active(&s).element(id).unwrap().curve {
        SketchEntity::Line { a, b } => (a, b),
        ref c => panic!("{c:?}"),
    };
    let ((a1, b1), (a3, b3)) = (ends(l1), ends(l3));
    let m = |p: DVec2| v(p.x, -p.y);
    assert!(
        m(a1).distance(b3) < 1e-9 && m(b1).distance(a3) < 1e-9,
        "{a1} {b1} {a3} {b3}"
    );
    assert_ne!(dof(&mut s).0, kangal_solve::Status::Inconsistent);
    // The dialog opened again on the same three shows it ticked; unticking
    // removes it.
    assert!(s.run("constraint_dialog"));
    for r in [Ref::curve(l1), Ref::curve(l3), Ref::H_AXIS] {
        s.click_point(r, false);
    }
    let ticked = s
        .dialog()
        .unwrap()
        .iter()
        .find(|f| f.key == "c_symmetric")
        .unwrap()
        .value;
    assert_eq!(ticked, FieldValue::Bool(true));
    s.set_field("c_symmetric", FieldValue::Bool(false));
    s.ok();
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Symmetric { .. })),
        0
    );
}

#[test]
fn two_points_and_an_axis_are_made_symmetric_in_the_dialog() {
    // Two points and the V axis.
    let mut s = sketcher();
    let l = draw_line(&mut s, (-12.0, 5.0), (10.0, 8.0));
    assert!(s.run("constraint_dialog"));
    s.click_point(Ref::start(l), false);
    s.click_point(Ref::end(l), false);
    s.click_point(Ref::V_AXIS, false);
    assert_eq!(offered(&s), ["c_symmetric"]);
    s.set_field("c_symmetric", FieldValue::Bool(true));
    s.ok();
    let (a, b) = match active(&s).element(l).unwrap().curve {
        SketchEntity::Line { a, b } => (a, b),
        ref c => panic!("{c:?}"),
    };
    assert!(v(-a.x, a.y).distance(b) < 1e-9, "{a} {b}");
    // A point, a line and an axis offer nothing: the dialog says so.
    assert!(s.run("constraint_dialog"));
    s.click_point(Ref::start(l), false);
    s.click_point(Ref::curve(l), false);
    s.click_point(Ref::H_AXIS, false);
    assert!(offered(&s).is_empty());
    s.ok();
    assert_eq!(s.error, Some("err_nothing_to_constrain"));
    s.cancel();
}

#[test]
fn a_circle_takes_a_distance_from_a_point_a_line_or_another_circle() {
    // A circle and the origin offer a Distance, measured from the centre as
    // circles are dimensioned; so do a circle and a line, and two circles.
    let mut s = sketcher();
    assert!(s.run("circle"));
    s.point(v(30.0, 40.0), 0.0);
    s.set_live("lf_radius", Some(FieldValue::Length(5.0)));
    let c = active(&s).elements.last().unwrap().id;
    assert!(s.run("circle"));
    s.point(v(-20.0, 10.0), 0.0);
    s.set_live("lf_radius", Some(FieldValue::Length(3.0)));
    let c2 = active(&s).elements.last().unwrap().id;
    let l = draw_line(&mut s, (-40.0, -15.0), (40.0, -12.0));
    for (pair, expected) in [
        ([Ref::ORIGIN, Ref::curve(c)], 50.0),
        ([Ref::curve(c2), Ref::curve(c)], 50.0f64.hypot(30.0)),
    ] {
        assert!(s.run("constraint_dialog"));
        s.click_point(pair[0], false);
        s.click_point(pair[1], false);
        assert_eq!(offered(&s)[0], "c_distance", "{pair:?}");
        s.set_field("c_distance", FieldValue::Bool(true));
        s.ok();
        let made = active(&s).constraints.last().unwrap().kind.clone();
        match made {
            ConstraintKind::Distance { a, b, value, .. } => {
                assert!((value - expected).abs() < 1e-9, "{value}");
                assert!(
                    a.part == crate::sketch::Part::Center || b.part == crate::sketch::Part::Center
                );
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(s.run("constraint_dialog"));
    s.click_point(Ref::curve(l), false);
    s.click_point(Ref::curve(c), false);
    assert_eq!(offered(&s), ["c_distance", "c_tangent"]);
    s.cancel();
}
