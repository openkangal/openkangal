// SPDX-License-Identifier: AGPL-3.0-or-later
//! Options of the Sketcher driven like a user (docs/design/sketch-options.md):
//! conics, spline definitions, kept patterns, distances from the sides of
//! circles, repeated corners and the ways to open a sketch.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::kernel::spline_shape::SplineForm;
use crate::naming::SubRef;
use crate::reference::PlaneDef;
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementId, Part, PatternLayout, Ref, Sketch, SketchEntity};
use glam::{DVec2, DVec3};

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

fn sketcher(s: &mut Session) {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
}

fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn curve(s: &Session, id: ElementId) -> SketchEntity {
    sketch(s).element(id).unwrap().curve.clone()
}

fn circle(s: &Session, id: ElementId) -> (DVec2, f64) {
    match curve(s, id) {
        SketchEntity::Circle { center, radius } => (center, radius),
        other => panic!("{other:?}"),
    }
}

/// Fixes element `id` where it is.
fn hold(s: &mut Session, id: ElementId) {
    let sk = s.cx.active_sketch.unwrap();
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    let fix = ConstraintKind::Fix {
        geom: Ref::curve(id),
        values: Vec::new(),
    };
    let fix = crate::constrain::on_current_branch(sketch, fix);
    sketch.constrain(fix);
    s.refresh();
    s.click_empty();
}

fn draw(s: &mut Session, command: &str, points: &[DVec2]) -> ElementId {
    assert!(s.run(command), "{command}");
    let before = sketch(s).elements.len();
    for &p in points {
        s.point(p, 0.0);
    }
    if command == "spline" {
        s.double_click();
    }
    sketch(s).elements[before].id
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    s.set_field(
        key,
        FieldValue::Choice {
            options: &[],
            selected,
        },
    );
}

fn number(s: &mut Session, key: &str, value: i64) {
    s.set_field(
        key,
        FieldValue::Integer {
            value,
            min: 0,
            max: 1000,
        },
    );
}

fn reopened(s: &Session) -> Session {
    let mut t = Session::new();
    assert!(t.opened(&s.cx.doc.to_json(), None));
    t
}

/// The value of the dimension `wanted` finds, set in its definition.
fn dimension(s: &mut Session, value: f64, wanted: impl Fn(&ConstraintKind) -> bool) {
    let id = sketch(s)
        .constraints
        .iter()
        .find(|c| c.kind.value().is_some() && wanted(&c.kind))
        .expect("the dimension")
        .id;
    s.edit_constraint(id);
    s.set_field("f_value", FieldValue::Length(value));
    s.ok();
    assert_eq!(s.error, None);
}

/// A plate 60 x 40, 20 high, with its lower left corner at the origin.
fn plate() -> (Session, FeatureId) {
    let mut s = Session::new();
    sketcher(&mut s);
    draw(&mut s, "rectangle", &[v(0.0, 0.0), v(60.0, 40.0)]);
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, None);
    let pad = id_of(&s, "Pad.1");
    (s, pad)
}

/// The edge of `body` whose middle lies at `at`.
fn edge(s: &Session, body: FeatureId, at: DVec3) -> SubRef {
    let solid = &s.cx.build.shape(body).unwrap().solid;
    let i = solid
        .edges
        .iter()
        .position(|e| e.eval((e.t0 + e.t1) / 2.0).distance(at) < 1e-6)
        .unwrap_or_else(|| panic!("no edge at {at}"));
    SubRef::Edge(i)
}

fn face(s: &Session, body: FeatureId, normal: DVec3) -> SubRef {
    let solid = &s.cx.build.shape(body).unwrap().solid;
    let i = solid
        .faces
        .iter()
        .position(|f| {
            f.plane().is_some_and(|p| {
                p.x.cross(p.y).dot(normal).abs() > 1.0 - 1e-9 && p.origin.dot(normal) > 1.0
            })
        })
        .expect("the face");
    SubRef::Face(i)
}

/// A dome: a parabola over its chord, padded. The segment of a parabola is
/// two thirds of the triangle of its ends and tangents.
#[test]
fn a_conic_keeps_its_parameter_through_the_file() {
    let mut s = Session::new();
    sketcher(&mut s);
    let dome = draw(
        &mut s,
        "conic",
        &[v(0.0, 0.0), v(40.0, 0.0), v(20.0, 30.0), v(20.0, 15.0)],
    );
    let rho = |s: &Session| match curve(s, dome) {
        SketchEntity::Spline { shape, .. } => match shape.form {
            SplineForm::Conic { rho } => rho,
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    assert!((rho(&s) - 0.5).abs() < 1e-6, "{}", rho(&s));
    let base = draw(&mut s, "line", &[v(0.0, 0.0), v(40.0, 0.0)]);
    assert_ne!(base, dome);
    // Fuller, by its definition.
    s.edit_point(Ref::curve(dome));
    assert_eq!(s.active_id(), Some("spline_edit"));
    s.set_field("conic_rho", FieldValue::Number(0.7));
    s.ok();
    assert_eq!(s.error, None);
    assert!((rho(&s) - 0.7).abs() < 1e-12);
    let shoulder = |s: &Session| {
        let c = curve(s, dome).spline_curve().unwrap();
        (0..=400)
            .map(|k| c.eval(c.domain()[0] + (c.domain()[1] - c.domain()[0]) * f64::from(k) / 400.0))
            .map(|p| p.y)
            .fold(0.0, f64::max)
    };
    assert!((shoulder(&s) - 21.0).abs() < 1e-3, "{}", shoulder(&s));
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.ok();
    assert_eq!(s.error, None);
    let t = reopened(&s);
    assert!(t.cx.build.shape(id_of(&t, "Pad.1")).is_some());
    let sid = id_of(&t, "Sketch.1");
    assert_eq!(
        t.cx.doc.sketch(sid).unwrap().elements,
        s.cx.doc.sketch(sid).unwrap().elements
    );
}

#[test]
fn a_spline_by_control_points_leaves_along_its_polygon() {
    let mut s = Session::new();
    sketcher(&mut s);
    assert!(s.run("spline"));
    choose(&mut s, "sp_points", 1);
    let points = [v(0.0, 0.0), v(10.0, 20.0), v(30.0, 20.0), v(40.0, 0.0)];
    for p in points {
        s.point(p, 0.0);
    }
    s.double_click();
    let id = sketch(&s).elements.last().unwrap().id;
    let c = curve(&s, id).spline_curve().expect("a curve");
    assert!(c.start().distance(points[0]) < 1e-9);
    assert!(c.end().distance(points[3]) < 1e-9);
    let leaves = c.start_tangent().normalize();
    assert!(leaves.perp_dot((points[1] - points[0]).normalize()).abs() < 1e-9);
    // It stays below the polygon.
    let [a, b] = c.domain();
    assert!(c.eval((a + b) / 2.0).y < 19.0);
}

/// A handle outline: the tangent at the middle point of a spline is set and
/// holds when the points beside it move.
#[test]
fn a_set_tangent_holds_in_the_middle_of_a_spline() {
    let mut s = Session::new();
    sketcher(&mut s);
    let points = [v(0.0, 0.0), v(20.0, 12.0), v(45.0, 5.0)];
    let id = draw(
        &mut s,
        "spline",
        &[points[0], points[1], points[2], points[2]],
    );
    s.edit_point(Ref::curve(id));
    number(&mut s, "sp_point", 2);
    s.set_field("sp_tangent", FieldValue::Bool(true));
    s.set_field("sp_angle", FieldValue::Angle(0.0));
    s.ok();
    assert_eq!(s.error, None);
    let level = |s: &Session| {
        let c = curve(s, id).spline_curve().unwrap();
        let [a, b] = c.domain();
        // The highest point is the middle one, where the tangent is level.
        (0..=4000)
            .map(|k| c.eval(a + (b - a) * f64::from(k) / 4000.0))
            .max_by(|p, q| p.y.total_cmp(&q.y))
            .unwrap()
    };
    assert!(level(&s).distance(points[1]) < 0.05, "{}", level(&s));
    s.edit_point(Ref::curve(id));
    number(&mut s, "sp_point", 3);
    s.set_field("sp_v", FieldValue::Length(-8.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(level(&s).distance(points[1]) < 0.05, "{}", level(&s));
}

/// A flange: one bolt hole patterned around the centre. A larger hole on a
/// larger circle changes all six.
#[test]
fn a_flange_of_slots_follows_its_original() {
    let mut s = Session::new();
    sketcher(&mut s);
    draw(&mut s, "circle", &[v(0.0, 0.0), v(50.0, 0.0)]);
    let hole = draw(&mut s, "circle", &[v(38.0, 0.0), v(42.0, 0.0)]);
    s.click_empty();
    s.click_element(hole, false);
    assert!(s.run("sketch_pattern"));
    choose(&mut s, "skp_type", 1);
    number(&mut s, "f_instances", 6);
    s.ok();
    assert_eq!(s.error, None);
    let holes = |s: &Session| -> Vec<(DVec2, f64)> {
        sketch(s)
            .elements
            .iter()
            .filter(|e| e.id == hole || e.id.0 > hole.0)
            .map(|e| circle(s, e.id))
            .collect()
    };
    let on_circle = |s: &Session, at: f64, radius: f64| {
        let all = holes(s);
        assert_eq!(all.len(), 6);
        for (k, (c, r)) in all.iter().enumerate() {
            let want = DVec2::from_angle(k as f64 * std::f64::consts::TAU / 6.0) * at;
            assert!(c.distance(want) < 1e-6, "{k}: {c} for {want}");
            assert!((r - radius).abs() < 1e-6, "{k}: {r}");
        }
    };
    on_circle(&s, 38.0, 4.0);
    // The original's definition.
    s.edit_point(Ref::curve(hole));
    assert_eq!(s.active_id(), Some("element_edit"));
    s.set_field("ee_centre_h", FieldValue::Length(35.0));
    s.set_field("ee_radius", FieldValue::Length(5.5));
    s.ok();
    assert_eq!(s.error, None);
    on_circle(&s, 35.0, 5.5);
    // One hole less, and the pad of the flange.
    let last = sketch(&s).elements.last().unwrap().id;
    s.click_element(last, false);
    assert!(s.run("delete"));
    assert_eq!(holes(&s).len(), 5);
    let kept = sketch(&s).constraints.iter().any(|c| {
        matches!(&c.kind, ConstraintKind::Pattern { copies, layout: PatternLayout::Circle { .. }, .. }
            if copies.len() == 4)
    });
    assert!(kept);
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.ok();
    assert_eq!(s.error, None);
    let t = reopened(&s);
    assert!(t.cx.build.shape(id_of(&t, "Pad.1")).is_some());
}

#[test]
fn a_row_of_holes_is_widened_and_lengthened() {
    let mut s = Session::new();
    sketcher(&mut s);
    let hole = draw(&mut s, "circle", &[v(10.0, 10.0), v(13.0, 10.0)]);
    s.click_empty();
    s.click_element(hole, false);
    assert!(s.run("sketch_pattern"));
    number(&mut s, "skp_number1", 3);
    s.set_field("skp_spacing1", FieldValue::Length(15.0));
    number(&mut s, "skp_number2", 2);
    s.set_field("skp_spacing2", FieldValue::Length(12.0));
    s.ok();
    assert_eq!(s.error, None);
    let centres = |s: &Session| -> Vec<DVec2> {
        let mut all: Vec<DVec2> = sketch(s)
            .elements
            .iter()
            .map(|e| circle(s, e.id).0)
            .collect();
        all.sort_by(|p, q| p.y.total_cmp(&q.y).then(p.x.total_cmp(&q.x)));
        all
    };
    let stand = |s: &Session, n: usize, dx: f64, dy: f64| {
        let all = centres(s);
        assert_eq!(all.len(), 2 * n);
        for (k, c) in all.iter().enumerate() {
            let want = v(10.0, 10.0) + v((k % n) as f64 * dx, (k / n) as f64 * dy);
            assert!(c.distance(want) < 1e-6, "{k}: {c} for {want}");
        }
    };
    stand(&s, 3, 15.0, 12.0);
    // The spacing is a dimension; the original is held.
    hold(&mut s, hole);
    dimension(
        &mut s,
        18.0,
        |k| matches!(k, ConstraintKind::Distance { value, .. } if (value - 15.0).abs() < 1e-9),
    );
    stand(&s, 3, 18.0, 12.0);
    // Edited again: one more column, the copies that stay keep their ids.
    let before: Vec<ElementId> = sketch(&s).elements.iter().map(|e| e.id).collect();
    let pattern = sketch(&s)
        .constraints
        .iter()
        .find(|c| matches!(c.kind, ConstraintKind::Pattern { .. }))
        .unwrap()
        .id;
    s.edit_constraint(pattern);
    assert_eq!(s.active_id(), Some("sketch_pattern"));
    number(&mut s, "skp_number1", 4);
    s.ok();
    assert_eq!(s.error, None);
    stand(&s, 4, 18.0, 12.0);
    assert!(before.iter().all(|id| sketch(&s).element(*id).is_some()));
}

/// The wall between a bore and an edge of the plate, typed as such.
#[test]
fn a_wall_is_dimensioned_from_the_side_of_a_bore() {
    let mut s = Session::new();
    sketcher(&mut s);
    let side = draw(&mut s, "line", &[v(0.0, 0.0), v(0.0, 40.0)]);
    let bore = draw(&mut s, "circle", &[v(20.0, 20.0), v(28.0, 20.0)]);
    hold(&mut s, side);
    s.click_empty();
    assert!(s.run("constraint"));
    choose(&mut s, "constraint_circles", 1);
    s.click_element(bore, false);
    s.click_element(side, false);
    s.point(v(6.0, 5.0), 0.0);
    let wall = |k: &ConstraintKind| {
        matches!(k, ConstraintKind::Distance { a, b, .. }
            if a.element() == Some(bore) && a.part == Part::Curve
                || b.element() == Some(bore) && b.part == Part::Curve)
    };
    let found = sketch(&s).constraints.iter().find(|c| wall(&c.kind));
    assert!((found.expect("the wall").kind.value().unwrap() - 12.0).abs() < 1e-9);
    dimension(&mut s, 5.0, wall);
    let (c, r) = circle(&s, bore);
    assert!((c.x - r - 5.0).abs() < 1e-6, "{c} {r}");
    // The definition measures the far side instead: nothing moves.
    let id = sketch(&s)
        .constraints
        .iter()
        .find(|c| wall(&c.kind))
        .unwrap()
        .id;
    s.edit_constraint(id);
    for key in ["f_circle_side_1", "f_circle_side_2"] {
        choose(&mut s, key, 2);
    }
    s.ok();
    assert_eq!(s.error, None);
    let value = sketch(&s).constraint(id).unwrap().kind.value().unwrap();
    assert!((value - (c.x + r)).abs() < 1e-6, "{value}");
    let (c2, r2) = circle(&s, bore);
    assert!(c2.distance(c) < 1e-6 && (r2 - r).abs() < 1e-6);
}

/// Two edges of a tilted roof give the plane of a sketch in one go.
#[test]
fn two_edges_make_the_plane_of_a_sketch() {
    let (mut s, pad) = plate();
    let low = edge(&s, pad, DVec3::new(30.0, 0.0, 0.0));
    let high = edge(&s, pad, DVec3::new(30.0, 40.0, 20.0));
    s.click_empty();
    let features = s.cx.doc.state.features.len();
    assert!(s.run("sketch"));
    choose(&mut s, "sk_plane_from", 1);
    s.click_sub(pad, low, false);
    s.click_sub(pad, high, false);
    assert_eq!(s.error, None);
    let sid = s.cx.active_sketch.expect("in the Sketcher");
    assert_eq!(s.cx.doc.state.features.len(), features + 2);
    let made =
        s.cx.doc
            .state
            .features
            .iter()
            .any(|f| matches!(f.kind, FeatureKind::RefPlane(PlaneDef::TwoLines { .. })));
    assert!(made);
    let plane = s.cx.sketch_plane(sid).unwrap();
    let normal = plane.x.cross(plane.y);
    let want = DVec3::new(0.0, -20.0, 40.0).normalize();
    assert!(normal.dot(want).abs() > 1.0 - 1e-9, "{normal}");
    // One undo step takes both away.
    s.run("exit_sketch");
    s.run("undo");
    assert_eq!(s.cx.doc.state.features.len(), features);
}

/// A face and two of its edges, selected before the command: the origin at
/// their corner, H along the first.
#[test]
fn a_face_and_two_edges_place_a_sketch() {
    let (mut s, pad) = plate();
    let top = face(&s, pad, DVec3::Z);
    let right = edge(&s, pad, DVec3::new(60.0, 20.0, 20.0));
    let back = edge(&s, pad, DVec3::new(30.0, 40.0, 20.0));
    s.click_empty();
    s.click_sub(pad, top, false);
    s.click_sub(pad, right, true);
    s.click_sub(pad, back, true);
    assert!(s.run("sketch"));
    let sid = s.cx.active_sketch.expect("in the Sketcher");
    let plane = s.cx.sketch_plane(sid).unwrap();
    assert!(plane.origin.distance(DVec3::new(60.0, 40.0, 20.0)) < 1e-9);
    assert!(plane.x.dot(DVec3::Y).abs() > 1.0 - 1e-9);
    // It follows the plate, also from the file.
    let t = reopened(&s);
    let again = t.cx.sketch_plane(sid).unwrap();
    assert!(again.origin.distance(plane.origin) < 1e-9);
}

#[test]
fn the_sketch_command_opens_a_picked_sketch_again() {
    let (mut s, _) = plate();
    let profile = id_of(&s, "Sketch.1");
    let features = s.cx.doc.state.features.len();
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(profile, false);
    assert_eq!(s.cx.active_sketch, Some(profile));
    assert_eq!(s.cx.doc.state.features.len(), features);
}

#[test]
fn the_origin_of_a_sketch_is_the_middle_of_an_edge() {
    let (mut s, pad) = plate();
    let top = face(&s, pad, DVec3::Z);
    let back = edge(&s, pad, DVec3::new(30.0, 40.0, 20.0));
    s.click_empty();
    assert!(s.run("positioned_sketch"));
    s.click_sub(pad, top, false);
    choose(&mut s, "f_pos_origin_kind", 1);
    s.click_sub(pad, back, false);
    s.ok();
    assert_eq!(s.error, None);
    let sid = s.cx.active_sketch.expect("in the Sketcher");
    let plane = s.cx.sketch_plane(sid).unwrap();
    assert!(plane.origin.distance(DVec3::new(30.0, 40.0, 20.0)) < 1e-9);
}

/// A curved slot from its centre line: offset to both sides with round ends,
/// padded. Its width changes with the one offset dimension.
#[test]
fn a_centre_line_becomes_a_slot_with_round_ends() {
    let mut s = Session::new();
    sketcher(&mut s);
    let a = draw(&mut s, "line", &[v(0.0, 0.0), v(30.0, 0.0)]);
    let b = draw(&mut s, "line", &[v(30.0, 0.0), v(30.0, 25.0)]);
    s.click_empty();
    s.click_element(a, false);
    s.click_element(b, true);
    assert!(s.run("offset"));
    s.set_field("f_distance", FieldValue::Length(4.0));
    s.set_field("f_both_sides", FieldValue::Bool(true));
    choose(&mut s, "f_offset_caps", 2);
    s.ok();
    assert_eq!(s.error, None);
    let arcs = sketch(&s)
        .elements
        .iter()
        .filter(|e| matches!(e.curve, SketchEntity::Arc { .. }))
        .count();
    assert_eq!(arcs, 2);
    let solved = crate::constrain::solve(&mut sketch(&s).clone(), &[]);
    assert!(solved.conflicting.is_empty() && solved.redundant.is_empty());
    // The centre line itself is no profile.
    for id in [a, b] {
        s.click_element(id, false);
        assert!(s.run("element_toggle"));
    }
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    // Two bars and the corner square's missing quarter: 8 x (30 + 25), and
    // the caps make one circle.
    let want = (8.0 * 55.0 + std::f64::consts::PI * 16.0) * 10.0;
    let got = super::modify_tests::volume(&s, id_of(&s, "Pad.1"));
    assert!((got - want).abs() < 5e-3 * want, "{got} for {want}");
}

/// A stepped bracket: height 10 inside 20. Both are changed to 30 inside 40
/// in one go; through the single steps the inner would leave the outer.
#[test]
fn several_dimensions_change_together() {
    let mut s = Session::new();
    sketcher(&mut s);
    let inner = draw(&mut s, "circle", &[v(0.0, 0.0), v(10.0, 0.0)]);
    let outer = draw(&mut s, "circle", &[v(0.0, 0.0), v(20.0, 0.0)]);
    for (id, at) in [(inner, v(12.0, 12.0)), (outer, v(24.0, 24.0))] {
        s.click_empty();
        assert!(s.run("constraint"));
        s.click_element(id, false);
        s.point(at, 0.0);
    }
    s.click_empty();
    assert!(s.run("edit_multi_constraint"));
    for (row, value) in [(0, 60.0), (1, 80.0)] {
        s.set_field(
            "f_dimensions",
            FieldValue::List {
                rows: 2,
                selected: Some(row),
            },
        );
        s.set_field("f_value", FieldValue::Length(value));
    }
    s.ok();
    assert_eq!(s.error, None);
    assert!((circle(&s, inner).1 - 30.0).abs() < 1e-6);
    assert!((circle(&s, outer).1 - 40.0).abs() < 1e-6);
    s.run("undo");
    assert!((circle(&s, inner).1 - 10.0).abs() < 1e-6);
}
