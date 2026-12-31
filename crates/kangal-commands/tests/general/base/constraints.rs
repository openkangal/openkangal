// SPDX-License-Identifier: AGPL-3.0-or-later
//! The constraint dialog, constraint symbols and dimensions.

use super::*;

#[test]
fn a_rectangle_comes_with_its_constraints_and_stays_one() {
    use crate::constrain::ElementStatus;
    use crate::sketch::ConstraintKind;
    use kangal_solve::Status;
    let mut s = Session::new();
    sketch_rectangle(&mut s);
    let sketch = id_of(&s, "Sketch.1");
    s.saved("part.kpart".into());
    s.activate(sketch);
    assert!(
        !s.cx.doc.is_modified(),
        "entering a solved sketch changes nothing"
    );
    let sk = s.cx.doc.sketch(sketch).unwrap();
    assert_eq!(
        sk.constraints.len(),
        9,
        "4 coincidences, 2 horizontal, 2 vertical, and the corner snapped to the origin"
    );
    assert!(sk
        .constraints
        .iter()
        .any(|c| matches!(c.kind, ConstraintKind::Horizontal { .. })));
    let solved = s.sketch_solved.clone().expect("solved on entering");
    assert_eq!(solved.status, Status::Under);
    assert_eq!(solved.dof, 2, "anchored at the origin: the size is free");
    assert!(solved.elements.iter().all(|e| e.1 == ElementStatus::Under));

    // Fix the width with a length: the right side moves, all stays square.
    let ids = elements(&s);
    s.click_element(ids[0], false);
    constraint_dialog(&mut s, "c_length", true);
    let solved = s.sketch_solved.clone().unwrap();
    assert_eq!(solved.dof, 1);
    let dims: Vec<_> = s.cx.doc.sketch(sketch).unwrap().constraints.clone();
    let length = dims.last().unwrap();
    assert_eq!(
        length.kind.value(),
        Some(40.0),
        "created at its measured value"
    );
}

#[test]
fn the_constraint_dialog_adds_and_removes_constraints() {
    use crate::sketch::ConstraintKind;
    use kangal_solve::Status;
    let mut s = Session::new();
    s.run("sketch");
    s.click(id_of(&s, "xy plane"), false);
    s.run("line");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(30.0, 4.0), 0.0);
    s.run("line");
    s.point(v(35.0, 10.0), 0.0);
    s.point(v(36.0, 30.0), 0.0);
    let ids = elements(&s);
    let sketch = s.cx.active_sketch.unwrap();

    // Nothing selected: the dialog opens with empty selection boxes, the
    // first one waiting for a pick; OK explains what is missing.
    assert!(s.run("constraint_dialog"));
    assert_eq!(s.notice, None);
    assert_eq!(s.active_id(), Some("constraint_dialog"));
    assert_eq!(s.prompt(), "Select the elements to constrain");
    let fields = s.dialog().unwrap();
    assert_eq!(fields.len(), 3, "three empty boxes, no constraints yet");
    assert_eq!(
        fields[0].value,
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    s.ok();
    assert_eq!(s.error, Some("err_select_to_constrain"));
    assert_eq!(s.active_id(), Some("constraint_dialog"), "still open");

    // Picking the line in the view fills the first box and offers what fits.
    s.click_element(ids[0], false);
    let fields = s.dialog().unwrap();
    assert_eq!(
        fields[0].value,
        FieldValue::Slot {
            filled: Some(crate::command::Pick::Sketch(Ref::curve(ids[0]))),
            active: false
        }
    );
    assert_eq!(
        fields[1].value,
        FieldValue::Slot {
            filled: None,
            active: true
        },
        "the next box waits"
    );
    assert_eq!(
        s.pick_name(&crate::command::Pick::Sketch(Ref::curve(ids[0]))),
        format!("Line.{}", ids[0].0)
    );
    let keys: Vec<&str> = fields.iter().skip(3).map(|f| f.key).collect();
    assert_eq!(
        keys,
        vec!["c_length", "c_horizontal", "c_vertical", "c_fix"]
    );
    s.set_field("c_horizontal", FieldValue::Bool(true));
    s.ok();
    let (a, b) = line_ends(&s, ids[0]);
    assert!((a.y - b.y).abs() < 1e-9, "now horizontal");

    // The end of the first line onto the start of the second.
    s.click_point(Ref::end(ids[0]), false);
    s.click_point(Ref::start(ids[1]), true);
    constraint_dialog(&mut s, "c_coincident", true);
    let (_, end0) = line_ends(&s, ids[0]);
    let (start1, _) = line_ends(&s, ids[1]);
    assert!(end0.abs_diff_eq(start1, 1e-9), "{end0} {start1}");

    // Relative to an axis: the distance of the second line's end from the
    // H axis, picked into the dialog's boxes.
    s.click_empty();
    s.run("constraint_dialog");
    s.click_point(Ref::end(ids[1]), false);
    s.click_point(Ref::H_AXIS, false);
    assert!(
        !s.dialog().unwrap().iter().any(|f| f.key == "c_midpoint"),
        "an axis has no middle"
    );
    assert_eq!(
        s.pick_name(&crate::command::Pick::Sketch(Ref::H_AXIS)),
        "H Axis"
    );
    s.set_field("c_distance", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.active_id(), None);
    let c =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .last()
            .unwrap()
            .clone();
    assert!(c.kind.refs().contains(&Ref::H_AXIS));
    assert!(c
        .kind
        .value()
        .is_some_and(|v| (v - line_ends(&s, ids[1]).1.y).abs() < 1e-9));

    // An emptied box takes the next pick: swap the first element.
    s.click_empty();
    s.run("constraint_dialog");
    s.click_element(ids[0], false);
    s.set_field(
        "f_element_1",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(s.dialog().unwrap().len(), 3, "emptied: nothing offered");
    s.click_element(ids[1], false);
    assert!(s.dialog().unwrap().iter().any(|f| f.key == "c_vertical"));
    s.cancel();

    // Two lines: perpendicular; the dialog shows it ticked next time.
    s.click_element(ids[0], false);
    s.click_element(ids[1], true);
    constraint_dialog(&mut s, "c_perpendicular", true);
    let (a1, b1) = line_ends(&s, ids[1]);
    assert!(
        (a1.x - b1.x).abs() < 1e-9,
        "perpendicular to a horizontal line"
    );
    // OK cleared the selection: select the two lines again.
    s.click_element(ids[0], false);
    s.click_element(ids[1], true);
    s.run("constraint_dialog");
    let ticked = s
        .dialog()
        .unwrap()
        .iter()
        .find(|f| f.key == "c_perpendicular")
        .unwrap()
        .value;
    assert_eq!(ticked, FieldValue::Bool(true));
    s.set_field("c_perpendicular", FieldValue::Bool(false));
    s.ok();
    assert!(!s
        .cx
        .doc
        .sketch(sketch)
        .unwrap()
        .constraints
        .iter()
        .any(|c| matches!(c.kind, ConstraintKind::Perpendicular { .. })));
    assert_eq!(s.sketch_solved.as_ref().unwrap().status, Status::Under);
}

#[test]
fn constraint_symbols_are_selected_and_deleted_and_conflicts_move_nothing() {
    use kangal_solve::Status;
    let mut s = Session::new();
    sketch_rectangle(&mut s);
    let sketch = id_of(&s, "Sketch.1");
    s.activate(sketch);
    let ids = elements(&s);

    // Fix the right side where it is, then ask it to be horizontal: its fixed
    // ends have different heights, so that conflicts. (Horizontal plus
    // vertical alone would not: the side could shrink to a point.)
    s.click_element(ids[1], false);
    constraint_dialog(&mut s, "c_fix", true);
    let before = s.cx.doc.sketch(sketch).unwrap().elements.clone();
    s.click_element(ids[1], false);
    constraint_dialog(&mut s, "c_horizontal", true);
    let solved = s.sketch_solved.clone().unwrap();
    assert_eq!(solved.status, Status::Inconsistent);
    assert!(!solved.conflicting.is_empty());
    assert_eq!(
        s.cx.doc.sketch(sketch).unwrap().elements,
        before,
        "nothing moved"
    );

    // Select the new constraint by its symbol and delete it.
    let newest =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .last()
            .unwrap()
            .id;
    s.click_constraint(newest, false);
    assert!(s.enabled("delete"));
    s.run("delete");
    assert!(s
        .cx
        .doc
        .sketch(sketch)
        .unwrap()
        .constraint(newest)
        .is_none());
    // Solvable again; the side's vertical is now redundant with its Fix.
    assert_eq!(s.sketch_solved.as_ref().unwrap().status, Status::Over);
    assert_eq!(
        s.cx.doc.sketch(sketch).unwrap().elements.len(),
        4,
        "only the constraint"
    );

    // Undo brings it back (and the conflict with it).
    s.run("undo");
    assert!(s
        .cx
        .doc
        .sketch(sketch)
        .unwrap()
        .constraint(newest)
        .is_some());
    assert_eq!(
        s.sketch_solved.as_ref().unwrap().status,
        Status::Inconsistent
    );
}

#[test]
fn dimensions_are_edited_by_value_and_geometry_is_dragged() {
    use crate::constrain::Drag;
    use crate::sketch::ConstraintKind;
    let mut s = Session::new();
    sketch_rectangle(&mut s);
    let sketch = id_of(&s, "Sketch.1");
    s.activate(sketch);
    let ids = elements(&s);
    // Fix the bottom left corner, so the rectangle cannot slide.
    s.click_point(Ref::start(ids[0]), false);
    constraint_dialog(&mut s, "c_fix", true);
    s.click_element(ids[0], false);
    constraint_dialog(&mut s, "c_length", true);
    let length =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .last()
            .unwrap()
            .id;

    // Double-click the dimension: a dialog with its value.
    s.edit_constraint(length);
    assert_eq!(s.active_id(), Some("dimension_edit"));
    assert_eq!(s.dialog().unwrap()[0].value, FieldValue::Length(40.0));
    s.set_field("f_value", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_value"), "zero is refused");
    s.set_field("f_value", FieldValue::Length(60.0));
    s.ok();
    assert_eq!(s.active_id(), None);
    let (a, b) = line_ends(&s, ids[1]);
    assert!(
        (a.x - 60.0).abs() < 1e-9 && (b.x - 60.0).abs() < 1e-9,
        "right side moved"
    );
    assert!(line_ends(&s, ids[2]).0.abs_diff_eq(b, 1e-9), "still closed");

    // Angles are edited in an angle field.
    s.click_element(ids[0], false);
    s.click_element(ids[1], true);
    constraint_dialog(&mut s, "c_angle", true);
    let angle =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .last()
            .unwrap()
            .clone();
    assert!(matches!(angle.kind, ConstraintKind::Angle { .. }));
    s.edit_constraint(angle.id);
    // A rectangle has this angle already: it is read-only.
    assert!(
        matches!(s.dialog().unwrap()[0].value, FieldValue::Reading { value: v, .. } if (v - std::f64::consts::FRAC_PI_2).abs() < 1e-9)
    );
    s.set_field("f_reference", FieldValue::Bool(false));
    assert!(matches!(s.dialog().unwrap()[0].value, FieldValue::Angle(_)));
    s.cancel();

    // Drag the top right corner: the height follows, the width is held by
    // its dimension; the whole drag is one undo step.
    let (_, corner) = line_ends(&s, ids[1]);
    assert!(s.drag_start());
    for k in 1..=5 {
        s.drag(&[Drag {
            point: Ref::end(ids[1]),
            to: corner + DVec2::new(10.0, 2.0 * k as f64),
        }]);
    }
    s.drag_end();
    let (_, moved) = line_ends(&s, ids[1]);
    assert!((moved.x - 60.0).abs() < 1e-9, "width held by its dimension");
    assert!(
        (moved.y - (corner.y + 10.0)).abs() < 1e-6,
        "height followed"
    );
    s.run("undo");
    assert!(line_ends(&s, ids[1]).1.abs_diff_eq(corner, 1e-12));
}
