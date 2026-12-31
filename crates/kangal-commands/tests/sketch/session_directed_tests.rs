// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dimensions between two points measured along H or V: the Constraint tool's
//! Measure direction row, the dialog's rows, editing, the degrees of freedom,
//! Point by Using Coordinates from a reference point and the journal.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::{ConstraintKind, Measure, Ref, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn sketcher() -> (Session, FeatureId) {
    let mut s = Session::new();
    let xy = s.cx.doc.state.features[0].id;
    assert!(s.run("sketch"));
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    (s, sketch)
}

/// Draws a point element and returns its reference.
fn point_at(s: &mut Session, sketch: FeatureId, p: DVec2) -> Ref {
    assert!(s.run("point"));
    s.point(p, 0.0);
    s.cancel();
    Ref::start(s.cx.doc.sketch(sketch).unwrap().elements.last().unwrap().id)
}

fn at(s: &Session, sketch: FeatureId, r: Ref) -> DVec2 {
    s.cx.doc.sketch(sketch).unwrap().point(&r).unwrap()
}

fn dof(s: &Session) -> usize {
    s.sketch_solved.as_ref().unwrap().dof
}

fn directed(s: &Session, sketch: FeatureId) -> Vec<(Measure, f64, i8)> {
    s.cx.doc
        .sketch(sketch)
        .unwrap()
        .constraints
        .iter()
        .filter_map(|c| match &c.kind {
            ConstraintKind::DirectedDistance {
                dir, value, side, ..
            } => Some((*dir, *value, *side)),
            _ => None,
        })
        .collect()
}

const MEASURES: [&str; 3] = ["measure_true", "measure_h", "measure_v"];

fn choose(s: &mut Session, selected: usize) {
    s.set_field(
        "constraint_measure",
        FieldValue::Choice {
            options: &MEASURES,
            selected,
        },
    );
}

/// The dimension between `a` and `b` in the given mode (0 true, 1 H, 2 V).
fn dimension(s: &mut Session, mode: usize, a: Ref, b: Ref) {
    assert!(s.run("constraint"));
    choose(s, mode);
    s.click_point(a, false);
    s.click_point(b, false);
    // Made; Esc leaves its value where the view puts it.
    assert_eq!(s.active_id(), Some("constraint"));
    s.cancel();
}

fn edit(s: &mut Session, sketch: FeatureId, index: usize, value: f64) {
    let id = s.cx.doc.sketch(sketch).unwrap().constraints[index].id;
    s.edit_constraint(id);
    s.set_field("f_value", FieldValue::Length(value));
    s.ok();
    assert_eq!(s.error, None);
}

#[test]
fn the_constraint_tool_offers_a_measure_direction_row() {
    let (mut s, _) = sketcher();
    assert!(s.run("constraint"));
    let settings = s.tool_settings().expect("a settings window");
    let row = settings.field("constraint_measure").expect("the row");
    assert_eq!(
        row.value,
        FieldValue::Choice {
            options: &MEASURES,
            selected: 0
        },
        "the true distance is the default"
    );
    // Contact has no such row.
    s.cancel();
    assert!(s.run("contact"));
    assert!(s.tool_settings().is_none());
}

#[test]
fn horizontal_and_vertical_dimensions_to_the_origin_place_the_point() {
    let (mut s, sketch) = sketcher();
    let p = point_at(&mut s, sketch, v(10.0, 4.0));
    assert_eq!(dof(&s), 2);
    dimension(&mut s, 1, p, Ref::ORIGIN);
    assert_eq!(directed(&s, sketch), vec![(Measure::Horizontal, 10.0, 1)]);
    assert_eq!(dof(&s), 1, "only the V difference is free");
    dimension(&mut s, 2, p, Ref::ORIGIN);
    assert_eq!(dof(&s), 0);
    // Editing the value moves the point along that direction only.
    edit(&mut s, sketch, 0, 25.0);
    assert!(at(&s, sketch, p).distance(v(25.0, 4.0)) < 1e-9);
    edit(&mut s, sketch, 1, 7.5);
    assert!(at(&s, sketch, p).distance(v(25.0, 7.5)) < 1e-9);
    // A value of 0 aligns the point with the origin.
    edit(&mut s, sketch, 0, 0.0);
    assert!(at(&s, sketch, p).distance(v(0.0, 7.5)) < 1e-9);
    assert_eq!(dof(&s), 0, "zero is still a dimension");
}

#[test]
fn the_side_is_kept_when_the_value_changes() {
    let (mut s, sketch) = sketcher();
    let p = point_at(&mut s, sketch, v(-6.0, -3.0));
    dimension(&mut s, 1, p, Ref::ORIGIN);
    dimension(&mut s, 2, p, Ref::ORIGIN);
    assert_eq!(
        directed(&s, sketch),
        vec![(Measure::Horizontal, 6.0, -1), (Measure::Vertical, 3.0, -1)]
    );
    edit(&mut s, sketch, 0, 15.0);
    edit(&mut s, sketch, 1, 1.0);
    assert!(at(&s, sketch, p).distance(v(-15.0, -1.0)) < 1e-9);
    // The magnitude is what the user sees and types; zero is accepted.
    edit(&mut s, sketch, 1, 0.0);
    assert!(at(&s, sketch, p).distance(v(-15.0, 0.0)) < 1e-9);
}

#[test]
fn a_dimension_between_two_free_points_leaves_the_rest_free() {
    let (mut s, sketch) = sketcher();
    let a = point_at(&mut s, sketch, v(2.0, 2.0));
    let b = point_at(&mut s, sketch, v(12.0, 9.0));
    assert_eq!(dof(&s), 4);
    dimension(&mut s, 1, b, a);
    assert_eq!(dof(&s), 3);
    edit(&mut s, sketch, 0, 4.0);
    let (pa, pb) = (at(&s, sketch, a), at(&s, sketch, b));
    assert!((pb.x - pa.x - 4.0).abs() < 1e-9);
}

#[test]
fn the_default_stays_the_true_distance() {
    let (mut s, sketch) = sketcher();
    let p = point_at(&mut s, sketch, v(3.0, 4.0));
    assert!(s.run("constraint"));
    s.click_point(p, false);
    s.click_point(Ref::ORIGIN, false);
    let c = &s.cx.doc.sketch(sketch).unwrap().constraints;
    assert!(
        matches!(c[0].kind, ConstraintKind::Distance { value, .. } if (value - 5.0).abs() < 1e-9)
    );
    assert!(directed(&s, sketch).is_empty());
}

#[test]
fn redundant_and_conflicting_directed_dimensions_are_reported() {
    let (mut s, sketch) = sketcher();
    let p = point_at(&mut s, sketch, v(3.0, 4.0));
    dimension(&mut s, 1, p, Ref::ORIGIN);
    dimension(&mut s, 2, p, Ref::ORIGIN);
    // The third is a size too many: read-only, unless it is wanted as one.
    dimension(&mut s, 0, p, Ref::ORIGIN);
    assert!(s.sketch_solved.as_ref().unwrap().redundant.is_empty());
    assert!(s.run("undo"));
    s.run("constraint");
    s.set_field(
        "constraint_surplus",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    s.click_point(p, false);
    s.click_point(Ref::ORIGIN, false);
    s.cancel();
    // H 3, V 4 and the true distance 5 agree: redundant, not conflicting.
    let solved = s.sketch_solved.as_ref().unwrap();
    assert_eq!(solved.dof, 0);
    assert!(!solved.redundant.is_empty());
    assert!(solved.conflicting.is_empty());
    // A different H value now conflicts with the true distance.
    let before = at(&s, sketch, p);
    let id = s.cx.doc.sketch(sketch).unwrap().constraints[0].id;
    s.edit_constraint(id);
    s.set_field("f_value", FieldValue::Length(9.0));
    s.ok();
    let solved = s.sketch_solved.as_ref().unwrap();
    assert!(!solved.conflicting.is_empty());
    assert_eq!(at(&s, sketch, p), before, "nothing moved");
}

#[test]
fn the_dialog_lists_the_directed_distances_for_two_points() {
    let (mut s, sketch) = sketcher();
    let p = point_at(&mut s, sketch, v(8.0, 5.0));
    s.click_point(p, false);
    s.click_point(Ref::ORIGIN, true);
    assert!(s.run("constraint_dialog"));
    let keys: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(keys.contains(&"c_distance_h") && keys.contains(&"c_distance_v"));
    s.set_field("c_distance_h", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(directed(&s, sketch).len(), 1);
    assert_eq!(directed(&s, sketch)[0].0, Measure::Horizontal);
    // Opened again on the same selection, the H row is ticked and the V one
    // is not: the two kinds are told apart.
    s.click_point(p, false);
    s.click_point(Ref::ORIGIN, true);
    assert!(s.run("constraint_dialog"));
    let ticked = |s: &Session, key: &str| {
        s.dialog()
            .unwrap()
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value)
    };
    assert_eq!(ticked(&s, "c_distance_h"), Some(FieldValue::Bool(true)));
    assert_eq!(ticked(&s, "c_distance_v"), Some(FieldValue::Bool(false)));
}

#[test]
fn point_by_coordinates_from_a_point_keeps_h_and_v_dimensions() {
    let (mut s, sketch) = sketcher();
    let at_ref = point_at(&mut s, sketch, v(3.0, 4.0));
    s.click_point(at_ref, false);
    assert!(s.run("point_coordinates"));
    s.set_field("pc_h", FieldValue::Length(2.0));
    s.set_field("pc_v", FieldValue::Length(-1.0));
    s.ok();
    assert_eq!(s.error, None);
    let new = Ref::start(s.cx.doc.sketch(sketch).unwrap().elements.last().unwrap().id);
    assert!(at(&s, sketch, new).distance(v(5.0, 3.0)) < 1e-9);
    assert_eq!(
        directed(&s, sketch),
        vec![(Measure::Horizontal, 2.0, 1), (Measure::Vertical, 1.0, -1)]
    );
    // The new point is fully placed relative to the reference: editing the
    // H dimension moves it.
    assert_eq!(dof(&s), 2, "only the reference point is free");
    edit(&mut s, sketch, 0, 6.0);
    let (r, n) = (at(&s, sketch, at_ref), at(&s, sketch, new));
    assert!((n.x - r.x - 6.0).abs() < 1e-9 && (n.y - r.y + 1.0).abs() < 1e-9);
    // One undo step removes the point and both dimensions.
    s.cancel();
    assert!(s.run("undo"), "the edit");
    assert!(s.run("undo"), "the point");
    assert!(directed(&s, sketch).is_empty());
}

#[test]
fn a_directed_dimension_is_recorded_and_replays() {
    let (mut s, sketch) = sketcher();
    let p = point_at(&mut s, sketch, v(10.0, 4.0));
    dimension(&mut s, 1, p, Ref::ORIGIN);
    edit(&mut s, sketch, 0, 12.0);
    let journal = s.journal();
    let mut t = Session::new();
    let result = t.replay(&journal);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(directed(&t, sketch), directed(&s, sketch));
    assert_eq!(
        t.cx.doc.sketch(sketch).unwrap().elements,
        s.cx.doc.sketch(sketch).unwrap().elements
    );
}

#[test]
fn the_sample_keeps_its_directed_distances() {
    let text = include_str!("../../../kangal-core/tests/samples/directed_distances.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    let sketch =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "Sketch.1")
            .map(|f| f.id)
            .unwrap();
    assert_eq!(
        directed(&s, sketch),
        vec![
            (Measure::Horizontal, 12.0, -1),
            (Measure::Vertical, 5.0, 1),
            (Measure::Horizontal, 7.0, 1),
            (Measure::Vertical, 3.0, 1),
        ]
    );
    // The stored geometry is current: opening moves nothing.
    assert!(!s.cx.doc.is_modified());
    let points: Vec<DVec2> =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .elements
            .iter()
            .filter_map(|e| match e.curve {
                SketchEntity::Point { p } => Some(p),
                _ => None,
            })
            .collect();
    assert_eq!(points, vec![v(-12.0, 5.0), v(-5.0, 8.0)]);
}
