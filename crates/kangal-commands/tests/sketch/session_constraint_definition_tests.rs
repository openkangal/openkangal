// SPDX-License-Identifier: AGPL-3.0-or-later
//! Constraint Definition and the part-wide constraint numbers: a
//! reference (driven) dimension follows the geometry, a deactivated constraint
//! is not solved, a distance's Measure direction and a circle's Radius /
//! Diameter switch, and one counter numbering the constraints of every sketch
//! of the part.

use crate::command::FieldValue;
use crate::doc::{Document, FeatureId};
use crate::session::Session;
use crate::sketch::{
    ConstraintId, ConstraintKind, ConstraintMode, ElementId, Measure, Ref, SketchEntity,
};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A sketch on the xy plane with a 60 mm line along x from the origin and
/// a circle of radius 5 at (30, 30), drawn with the tools.
fn plate(s: &mut Session) -> (FeatureId, ElementId, ElementId) {
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("a sketch");
    assert!(s.run("line"));
    s.point(v(0.0, 0.0), 0.5);
    s.point(v(60.0, 0.0), 0.5);
    let line = last_element(s, sketch);
    assert!(s.run("circle"));
    s.point(v(30.0, 30.0), 0.0);
    s.point(v(35.0, 30.0), 0.0);
    let circle = last_element(s, sketch);
    s.cancel();
    (sketch, line, circle)
}

fn last_element(s: &Session, sketch: FeatureId) -> ElementId {
    s.cx.doc.sketch(sketch).unwrap().elements.last().unwrap().id
}

/// Places the quick Constraint tool's dimension of one element.
fn dimension(s: &mut Session, sketch: FeatureId, e: ElementId, at: DVec2) -> ConstraintId {
    assert!(s.run("constraint"));
    s.click_element(e, false);
    s.hover(at, 0.0);
    s.point(at, 0.0);
    assert_eq!(s.active_id(), None);
    s.cx.doc
        .sketch(sketch)
        .unwrap()
        .constraints
        .iter()
        .rev()
        .find(|c| c.kind.value().is_some())
        .unwrap()
        .id
}

fn kind(s: &Session, sketch: FeatureId, id: ConstraintId) -> ConstraintKind {
    s.cx.doc
        .sketch(sketch)
        .unwrap()
        .constraint(id)
        .unwrap()
        .kind
        .clone()
}

fn length_of(s: &Session, sketch: FeatureId, line: ElementId) -> f64 {
    match s
        .cx
        .doc
        .sketch(sketch)
        .unwrap()
        .element(line)
        .unwrap()
        .curve
    {
        SketchEntity::Line { a, b } => a.distance(b),
        _ => panic!("not a line"),
    }
}

/// Adds `kind` to the sketch as a program would, then lets the session
/// solve it.
fn add(s: &mut Session, sketch: FeatureId, kind: ConstraintKind) -> ConstraintId {
    s.cx.doc.checkpoint();
    let id = s.cx.doc.sketch_mut(sketch).unwrap().constrain(kind);
    s.refresh();
    id
}

fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

#[test]
fn a_reference_dimension_follows_the_geometry_and_is_not_solved() {
    let mut s = Session::new();
    let (sketch, line, _) = plate(&mut s);
    let id = dimension(&mut s, sketch, line, v(30.0, -10.0));
    s.edit_constraint(id);
    assert_eq!(s.active_id(), Some("dimension_edit"));
    s.set_field("f_reference", FieldValue::Bool(true));
    s.ok();
    let c =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraint(id)
            .unwrap()
            .clone();
    assert_eq!(c.mode, ConstraintMode::Reference);
    assert!(!c.drives());
    // A driving length of 40 on the same line is not a repeat: the
    // reference reads the new length.
    add(
        &mut s,
        sketch,
        ConstraintKind::Length {
            line: Ref::curve(line),
            value: 40.0,
        },
    );
    assert!((length_of(&s, sketch, line) - 40.0).abs() < 1e-6);
    assert!((kind(&s, sketch, id).value().unwrap() - 40.0).abs() < 1e-6);
    assert!(crate::constrain::unsolved(s.cx.doc.sketch(sketch).unwrap()).is_none());
    // Saved and read back, it stays a reference.
    let back = Document::from_json(&s.document_text()).unwrap();
    let c = back.sketch(sketch).unwrap().constraint(id).unwrap();
    assert_eq!(c.mode, ConstraintMode::Reference);
}

#[test]
fn a_deactivated_constraint_stays_but_is_not_solved() {
    let mut s = Session::new();
    let (sketch, line, _) = plate(&mut s);
    let id = dimension(&mut s, sketch, line, v(30.0, -10.0));
    assert!(s.set_constraint_deactivated(id, true));
    assert!(
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraint(id)
            .unwrap()
            .deactivated
    );
    // Its value changes nothing now.
    s.cx.doc.checkpoint();
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .constraints
        .iter_mut()
        .find(|c| c.id == id)
        .unwrap()
        .kind
        .set_value(25.0);
    s.refresh();
    assert!((length_of(&s, sketch, line) - 60.0).abs() < 1e-6);
    // Activated again, it drives the line.
    assert!(s.set_constraint_deactivated(id, false));
    assert!((length_of(&s, sketch, line) - 25.0).abs() < 1e-6);
    // One undo step each.
    assert!(s.run("undo"));
    assert!(
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraint(id)
            .unwrap()
            .deactivated
    );
    // The dialog's Deactivate does the same.
    s.edit_constraint(id);
    s.set_field("f_deactivate", FieldValue::Bool(false));
    s.ok();
    assert!(
        !s.cx
            .doc
            .sketch(sketch)
            .unwrap()
            .constraint(id)
            .unwrap()
            .deactivated
    );
}

#[test]
fn the_radius_diameter_switch_keeps_the_circle() {
    let mut s = Session::new();
    let (sketch, _, circle) = plate(&mut s);
    let id = dimension(&mut s, sketch, circle, v(40.0, 40.0));
    // A full circle gets a diameter.
    assert!(
        matches!(kind(&s, sketch, id), ConstraintKind::Diameter { value, .. } if (value - 10.0).abs() < 1e-6)
    );
    s.edit_constraint(id);
    s.set_field("f_radius_diameter", choice(0));
    s.ok();
    assert!(
        matches!(kind(&s, sketch, id), ConstraintKind::Radius { value, .. } if (value - 5.0).abs() < 1e-6)
    );
}

#[test]
fn the_measure_direction_turns_a_length_into_a_horizontal_distance_and_back() {
    let mut s = Session::new();
    let (sketch, line, _) = plate(&mut s);
    let id = dimension(&mut s, sketch, line, v(30.0, -10.0));
    s.edit_constraint(id);
    s.set_field("f_measure_dir", choice(1));
    s.ok();
    match kind(&s, sketch, id) {
        ConstraintKind::DirectedDistance { dir, value, .. } => {
            assert_eq!(dir, Measure::Horizontal);
            assert!((value - 60.0).abs() < 1e-6);
        }
        other => panic!("{other:?}"),
    }
    s.edit_constraint(id);
    s.set_field("f_measure_dir", choice(0));
    s.ok();
    assert!(
        matches!(kind(&s, sketch, id), ConstraintKind::Length { value, .. } if (value - 60.0).abs() < 1e-6)
    );
}

#[test]
fn constraints_are_numbered_across_the_part() {
    let mut s = Session::new();
    let (first, line, circle) = plate(&mut s);
    dimension(&mut s, first, line, v(30.0, -10.0));
    dimension(&mut s, first, circle, v(40.0, 40.0));
    let made = s.cx.doc.sketch(first).unwrap().constraints.len() as u32;
    assert!(made >= 2);
    let numbers: Vec<u32> =
        s.cx.doc
            .sketch(first)
            .unwrap()
            .constraints
            .iter()
            .map(|c| c.number)
            .collect();
    assert_eq!(numbers, (1..=made).collect::<Vec<_>>());
    assert!(s.run("exit_sketch"));
    let (second, line2, _) = plate(&mut s);
    let id = dimension(&mut s, second, line2, v(30.0, -10.0));
    let c =
        s.cx.doc
            .sketch(second)
            .unwrap()
            .constraint(id)
            .unwrap()
            .clone();
    // The second sketch goes on after the first one's numbers.
    assert!(c.number > made, "{} after {made}", c.number);
    assert_eq!(c.name(), format!("Length.{}", c.number));
    let back = Document::from_json(&s.document_text()).unwrap();
    assert_eq!(back.state, s.cx.doc.state);
}

// ---- Geometrical / Dimensional Constraints toggles ----------------------------

/// A sketch on the xy plane being edited.
fn sketcher(s: &mut Session) -> FeatureId {
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.cx.active_sketch.expect("a sketch")
}

fn constraints(s: &Session, sketch: FeatureId) -> Vec<ConstraintKind> {
    s.cx.doc
        .sketch(sketch)
        .unwrap()
        .constraints
        .iter()
        .map(|c| c.kind.clone())
        .collect()
}

#[test]
fn with_geometrical_constraints_off_a_rectangle_has_no_constraints() {
    let mut s = Session::new();
    let sketch = sketcher(&mut s);
    assert_eq!(s.checked("geometrical_constraints"), Some(true));
    assert!(s.run("geometrical_constraints"));
    assert_eq!(s.checked("geometrical_constraints"), Some(false));
    assert!(s.run("rectangle"));
    s.point(v(10.0, 10.0), 0.0);
    s.point(v(40.0, 30.0), 0.0);
    assert_eq!(s.cx.doc.sketch(sketch).unwrap().elements.len(), 4);
    assert!(
        constraints(&s, sketch).is_empty(),
        "{:?}",
        constraints(&s, sketch)
    );
    // On again, the next rectangle is held together.
    assert!(s.run("geometrical_constraints"));
    assert!(s.run("rectangle"));
    s.point(v(50.0, 10.0), 0.0);
    s.point(v(80.0, 30.0), 0.0);
    assert!(!constraints(&s, sketch).is_empty());
}

#[test]
fn with_dimensional_constraints_off_a_typed_length_makes_no_dimension() {
    let mut s = Session::new();
    let sketch = sketcher(&mut s);
    assert!(s.run("dimensional_constraints"));
    assert!(s.run("line"));
    s.point(v(0.0, 0.0), 0.0);
    s.set_live("lf_length", Some(FieldValue::Length(20.0)));
    s.point(v(20.0, 0.0), 0.0);
    let line = last_element(&s, sketch);
    assert!((length_of(&s, sketch, line) - 20.0).abs() < 1e-9);
    assert!(constraints(&s, sketch).iter().all(|k| k.value().is_none()));
    // The constraint tools still make dimensions.
    dimension(&mut s, sketch, line, v(10.0, -10.0));
    assert!(constraints(&s, sketch).iter().any(|k| k.value().is_some()));
}

/// With Shift held (SmartPick off) a line drawn near level and from near an
/// existing end lands where it was clicked, with no horizontal and no
/// coincidence; a trim tool still finds its curve.
#[test]
fn shift_turns_smartpick_off_for_creation_tools_only() {
    let mut s = Session::new();
    let sketch = sketcher(&mut s);
    assert!(s.run("line"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(10.0, 0.0), 0.0);
    let before = constraints(&s, sketch).len();
    s.set_smartpick_off(true);
    assert!(s.run("line"));
    s.point(v(10.2, 0.1), 1.0);
    s.point(v(20.0, 0.3), 1.0);
    let line = last_element(&s, sketch);
    match s
        .cx
        .doc
        .sketch(sketch)
        .unwrap()
        .element(line)
        .unwrap()
        .curve
    {
        SketchEntity::Line { a, b } => {
            assert!(a.distance(v(10.2, 0.1)) < 1e-9 && b.distance(v(20.0, 0.3)) < 1e-9);
        }
        _ => unreachable!(),
    }
    assert_eq!(
        constraints(&s, sketch).len(),
        before,
        "{:?}",
        constraints(&s, sketch)
    );
    // Quick Trim is not a creation tool: the click still finds the line.
    assert!(s.run("quick_trim"));
    s.point(v(15.0, 0.25), 1.0);
    assert!(s.cx.doc.sketch(sketch).unwrap().element(line).is_none());
    s.set_smartpick_off(false);
}

/// A whole part: two sketches, the first with a
/// reference length and a deactivated diameter, the second numbered on
/// after the first.
fn numbered_part() -> Session {
    let mut s = Session::new();
    let (first, line, circle) = plate(&mut s);
    let length = dimension(&mut s, first, line, v(30.0, -10.0));
    s.edit_constraint(length);
    s.set_field("f_reference", FieldValue::Bool(true));
    s.ok();
    let diameter = dimension(&mut s, first, circle, v(40.0, 40.0));
    assert!(s.set_constraint_deactivated(diameter, true));
    assert!(s.run("exit_sketch"));
    let (second, line2, _) = plate(&mut s);
    dimension(&mut s, second, line2, v(30.0, -10.0));
    assert!(s.run("exit_sketch"));
    s.refresh();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.cx.doc.state.name = "numbered constraints".into();
    s
}

#[test]
fn a_saved_part_keeps_its_modes_and_numbers() {
    let t = numbered_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let sketches: Vec<&crate::sketch::Sketch> =
        s.cx.doc
            .state
            .features
            .iter()
            .filter_map(|f| match &f.kind {
                crate::doc::FeatureKind::Sketch(k) => Some(k),
                _ => None,
            })
            .collect();
    assert!(sketches[0].constraints.iter().any(|c| c.is_reference()));
    assert!(sketches[0].constraints.iter().any(|c| c.deactivated));
    let top = sketches[0]
        .constraints
        .iter()
        .map(|c| c.number)
        .max()
        .unwrap();
    assert!(sketches[1].constraints.iter().all(|c| c.number > top));
}

/// Reconnect: a dimension goes from the end of the line to its start, with
/// the value the geometry has; what does not suit is refused with a note.
#[test]
fn a_constraint_is_put_on_another_element() {
    let mut s = Session::new();
    let (sketch, line, circle) = plate(&mut s);
    // The distance of the line's end from the circle's centre.
    s.click_empty();
    assert!(s.run("constraint"));
    s.click_point(Ref::end(line), false);
    s.click_point(Ref::center(circle), false);
    s.point(v(50.0, 20.0), 0.0);
    let id =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .last()
            .unwrap()
            .id;
    let undo_text = s.cx.doc.to_json_at(None);
    s.edit_constraint(id);
    let slot = |s: &Session, key: &str| s.dialog().unwrap().into_iter().find(|f| f.key == key);
    // Nothing is picked until a box is clicked.
    assert_eq!(s.request().pick, None);
    let boxed = slot(&s, "f_element_1").expect("a box").value;
    let first = matches!(boxed, FieldValue::Slot { filled: Some(crate::command::Pick::Sketch(r)), .. } if r == Ref::end(line));
    let key = if first { "f_element_1" } else { "f_element_2" };
    s.set_field(
        key,
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert!(s.request().pick.is_some());
    // The same element twice does not go.
    s.click_point(Ref::center(circle), false);
    assert_eq!(
        slot(&s, "f_reconnect_state").unwrap().value,
        FieldValue::Info("err_reconnect")
    );
    s.click_point(Ref::start(line), false);
    let expected = 30.0 * 2.0_f64.sqrt();
    match slot(&s, "f_value").unwrap().value {
        FieldValue::Length(x) => assert!((x - expected).abs() < 1e-9, "{x}"),
        other => panic!("{other:?}"),
    }
    s.ok();
    assert_eq!(s.error, None);
    let c =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraint(id)
            .unwrap()
            .clone();
    let refs = c.kind.refs();
    assert!(refs.contains(&Ref::start(line)) && refs.contains(&Ref::center(circle)));
    // It drives the new element; one undo step takes it back.
    s.edit_constraint(id);
    s.set_field("f_value", FieldValue::Length(50.0));
    s.ok();
    let sk = s.cx.doc.sketch(sketch).unwrap();
    let at = |r: Ref| sk.point(&r).unwrap();
    assert!((at(Ref::start(line)).distance(at(Ref::center(circle))) - 50.0).abs() < 1e-7);
    assert!(s.run("undo"));
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.to_json_at(None), undo_text);
}

/// A geometric constraint opens too: a Horizontal moves to another line.
#[test]
fn a_geometric_constraint_is_put_on_another_line() {
    let mut s = Session::new();
    let (sketch, ..) = plate(&mut s);
    // One level line beside the H axis (the plate's lies on it, and needs no
    // constraint to be level), one slanted.
    assert!(s.run("line"));
    s.point(v(5.0, -20.0), 0.0);
    s.point(v(45.0, -20.0), 0.0);
    let line = last_element(&s, sketch);
    s.cancel();
    assert!(s.run("line"));
    s.point(v(5.0, 50.0), 0.0);
    s.point(v(45.0, 58.0), 0.0);
    s.cancel();
    let slanted = last_element(&s, sketch);
    let on_line = |s: &Session, e: ElementId| {
        let sk = s.cx.doc.sketch(sketch).unwrap();
        sk.constraints
            .iter()
            .find(|c| {
                c.kind
                    == ConstraintKind::Horizontal {
                        line: Ref::curve(e),
                    }
            })
            .map(|c| c.id)
    };
    let id = on_line(&s, line).expect("drawn level");
    s.edit_constraint(id);
    assert_eq!(s.active_id(), Some("dimension_edit"));
    s.set_field(
        "f_element_1",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_element(slanted, false);
    s.ok();
    assert_eq!(on_line(&s, slanted), Some(id));
    assert_eq!(on_line(&s, line), None);
    let sk = s.cx.doc.sketch(sketch).unwrap();
    let SketchEntity::Line { a, b } = sk.element(slanted).unwrap().curve else {
        panic!("a line")
    };
    assert!((a.y - b.y).abs() < 1e-9);
}
