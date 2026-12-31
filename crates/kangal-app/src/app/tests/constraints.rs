// SPDX-License-Identifier: AGPL-3.0-or-later
//! Constraints, dimensions and element types in the sketcher.

use super::*;

#[test]
fn constraints_from_the_dialog_show_as_symbols_that_can_be_deleted() {
    use kangal_core::sketch::{ConstraintKind, Ref};
    let mut h = harness();
    rectangle_sketch(&mut h);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    let count = |h: &Harness<'static, App>| {
        h.state()
            .session
            .cx
            .doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .len()
    };
    assert_eq!(
        count(&h),
        9,
        "the rectangle's own constraints and its corner on the origin"
    );

    // Click the middle of the bottom side, then the dialog.
    let bottom_middle = on_xy(&h, 20.0, 0.0);
    click_at(&mut h, bottom_middle);
    let bottom = h.state().session.cx.selected_elements(sketch)[0];
    press(&mut h, "Constraints Defined in Dialog Box");
    h.get_by_label("Constraint Definition");
    press(&mut h, "Length");
    press(&mut h, "OK");
    assert_eq!(count(&h), 10);
    let length = {
        let sk = h.state().session.cx.doc.sketch(sketch).unwrap();
        let c = sk.constraints.last().unwrap();
        assert!(matches!(c.kind, ConstraintKind::Length { .. }));
        assert_eq!(c.kind.refs(), vec![Ref::curve(bottom)]);
        c.id
    };

    // Its symbol is drawn and can be picked and deleted.
    let at = h
        .state()
        .viewport
        .symbol_position(&h.state().session, length)
        .expect("a symbol");
    click_at(&mut h, at);
    assert_eq!(
        h.state().session.cx.selected_constraints(sketch),
        vec![length]
    );
    h.key_press(Key::Delete);
    h.run_steps(3);
    assert_eq!(count(&h), 9);

    // A corner is picked as a point, not as one of its lines.
    let corner = on_xy(&h, 40.0, 20.0);
    click_at(&mut h, corner);
    let picked = h.state().session.cx.selected_refs(sketch);
    assert_eq!(picked.len(), 1);
    assert!(matches!(
        picked[0].part,
        kangal_core::sketch::Part::Start | kangal_core::sketch::Part::End
    ));
}

#[test]
fn hidden_constraint_symbols_cannot_be_picked() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    let bottom_middle = on_xy(&h, 20.0, 0.0);
    click_at(&mut h, bottom_middle);
    press(&mut h, "Constraints Defined in Dialog Box");
    press(&mut h, "Length");
    press(&mut h, "OK");
    let length = h
        .state()
        .session
        .cx
        .doc
        .sketch(sketch)
        .unwrap()
        .constraints
        .last()
        .unwrap()
        .id;
    let at = h
        .state()
        .viewport
        .symbol_position(&h.state().session, length)
        .expect("a symbol");
    // Drawn: a click on it picks it (checked by the test above). Hidden:
    // the same click picks no constraint.
    let mut options = h.state().session.options().clone();
    options.show_constraints = false;
    h.state_mut().session.set_options(options);
    h.run_steps(2);
    assert_eq!(
        h.state()
            .viewport
            .symbol_position(&h.state().session, length),
        None
    );
    click_at(&mut h, at);
    assert!(h.state().session.cx.selected_constraints(sketch).is_empty());
}

/// The palette's two toggles: the dimensions and the other symbols are
/// hidden apart, and what is hidden is not picked.
#[test]
fn the_symbols_and_the_dimensions_are_hidden_apart() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    let session = &mut h.state_mut().session;
    let sketch = session.cx.active_sketch.unwrap();
    let side = session.cx.doc.sketch(sketch).unwrap().elements[0].id;
    session.click_empty();
    assert!(session.run("constraint"));
    session.click_element(side, false);
    session.point(glam::DVec2::new(5.0, -10.0), 0.0);
    session.cancel();
    h.run_steps(2);
    let shown = |h: &Harness<'static, App>, dimension: bool| {
        let session = &h.state().session;
        let sketch = session.cx.doc.sketch(sketch).unwrap();
        let of_kind = sketch
            .constraints
            .iter()
            .filter(|c| c.kind.value().is_some() == dimension);
        of_kind
            .filter(|c| h.state().viewport.symbol_position(session, c.id).is_some())
            .count()
    };
    let (values, symbols) = (shown(&h, true), shown(&h, false));
    assert!(values > 0 && symbols > 0, "{values} {symbols}");
    assert!(h.state_mut().session.run("show_dimensional"));
    assert_eq!((shown(&h, true), shown(&h, false)), (0, symbols));
    assert!(h.state_mut().session.run("show_geometrical"));
    assert_eq!((shown(&h, true), shown(&h, false)), (0, 0));
    assert!(h.state_mut().session.run("show_dimensional"));
    assert_eq!((shown(&h, true), shown(&h, false)), (values, 0));
}

#[test]
fn dimensions_open_on_double_click_and_geometry_follows_a_drag() {
    use kangal_core::sketch::SketchEntity;
    let mut h = harness();
    rectangle_sketch(&mut h);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    let line = |h: &Harness<'static, App>, i: usize| match h
        .state()
        .session
        .cx
        .doc
        .sketch(sketch)
        .unwrap()
        .elements[i]
        .curve
    {
        SketchEntity::Line { a, b } => (a, b),
        _ => panic!("a line"),
    };

    // Drag the right side to the right: it moves, the top and bottom follow.
    let before = line(&h, 1);
    let from = on_xy(&h, 40.0, 10.0);
    let to = on_xy(&h, 55.0, 10.0);
    drag(&mut h, from, to);
    let (a, b) = line(&h, 1);
    assert!(
        (a.x - 55.0).abs() < 0.5 && (b.x - 55.0).abs() < 0.5,
        "{a} {b}"
    );
    assert!(line(&h, 0).1.abs_diff_eq(a, 1e-9), "still closed");
    assert!(
        h.state().session.cx.selection.is_empty(),
        "a drag is not a trap"
    );
    // One undo step for the whole drag.
    h.state_mut().session.run("undo");
    h.run_steps(2);
    assert_eq!(line(&h, 1), before);

    // Give the bottom a length, then double-click its value.
    let bottom_middle = on_xy(&h, 20.0, 0.0);
    click_at(&mut h, bottom_middle);
    press(&mut h, "Constraints Defined in Dialog Box");
    press(&mut h, "Length");
    press(&mut h, "OK");
    let id = h
        .state()
        .session
        .cx
        .doc
        .sketch(sketch)
        .unwrap()
        .constraints
        .last()
        .unwrap()
        .id;
    let at = h
        .state()
        .viewport
        .symbol_position(&h.state().session, id)
        .unwrap();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(2);
    for pressed in [true, false, true, false] {
        h.event(button(pressed));
        h.run_steps(1);
    }
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("dimension_edit"));
    h.get_by_label("Value");
    h.state_mut()
        .session
        .set_field("f_value", kangal_core::command::FieldValue::Length(25.0));
    press(&mut h, "OK");
    let (a, b) = line(&h, 0);
    assert!((a.distance(b) - 25.0).abs() < 1e-9);
}

#[test]
fn the_constraint_command_places_a_dimension_that_can_be_moved() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    let last = |h: &Harness<'static, App>| {
        h.state()
            .session
            .cx
            .doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .last()
            .unwrap()
            .clone()
    };
    press(&mut h, "Constraint");
    h.get_by_label("Select the element to constrain");
    let bottom = on_xy(&h, 20.0, 0.0);
    click_at(&mut h, bottom);
    // The dimension follows the cursor before it is placed.
    for (x, y) in [(5.0, -6.0), (25.0, -10.0)] {
        let at = on_xy(&h, x, y);
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(2);
        let (_, label) = h.state().session.dimension_preview().expect("a preview");
        assert!(
            (label - kangal_core::DVec2::new(x, y)).length() < 0.5,
            "{label}"
        );
    }
    let place = on_xy(&h, 25.0, -10.0);
    click_at(&mut h, place);
    assert!(h.state().session.dimension_preview().is_none());
    let c = last(&h);
    assert!(c.kind.value().is_some_and(|v| (v - 40.0).abs() < 0.5));
    let placed = |h: &Harness<'static, App>, c: &kangal_core::sketch::Constraint| {
        let sk = h.state().session.cx.doc.sketch(sketch).unwrap();
        sk.constraint(c.id).unwrap().label_point(sk)
    };
    let label = placed(&h, &c).expect("placed where clicked");
    assert!((label - kangal_core::DVec2::new(25.0, -10.0)).length() < 0.5);
    assert_eq!(h.state().session.active_id(), None);

    // Drag the value somewhere else.
    let from = h
        .state()
        .viewport
        .symbol_position(&h.state().session, c.id)
        .unwrap();
    let to = on_xy(&h, 10.0, -18.0);
    drag(&mut h, from, to);
    let moved = placed(&h, &c).unwrap();
    assert!(moved.y < label.y - 4.0, "{moved} vs {label}");
    assert!(
        h.state().session.cx.selection.is_empty(),
        "moving a value is not a trap"
    );
}

#[test]
fn a_dimension_of_two_elements_follows_the_mouse_and_a_click_places_it() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    let newest = |h: &Harness<'static, App>| {
        let sk = h.state().session.cx.doc.sketch(sketch).unwrap();
        let c = sk
            .constraints
            .iter()
            .rev()
            .find(|c| c.kind.value().is_some())
            .unwrap();
        (c.clone(), c.label_point(sk))
    };
    // The bottom and the top edge: their distance, made at the second pick.
    press(&mut h, "Constraint");
    let (bottom, top) = (on_xy(&h, 20.0, 0.0), on_xy(&h, 20.0, 20.0));
    click_at(&mut h, bottom);
    click_at(&mut h, top);
    let (c, label) = newest(&h);
    assert!(c.kind.value().is_some_and(|v| (v - 20.0).abs() < 1e-6));
    assert_eq!(label, None);
    assert_eq!(h.state().session.active_id(), Some("constraint"));
    // Its value follows the mouse.
    for (x, y) in [(55.0, 10.0), (63.0, 31.0)] {
        let at = on_xy(&h, x, y);
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(2);
        let (_, shown) = h.state().session.dimension_preview().expect("a preview");
        assert!(
            (shown - kangal_core::DVec2::new(x, y)).length() < 0.5,
            "{shown}"
        );
        assert_eq!(h.state().session.placing_dimension(), Some(c.id));
    }
    // A click puts it there and ends the command.
    let place = on_xy(&h, 63.0, 31.0);
    click_at(&mut h, place);
    assert_eq!(h.state().session.active_id(), None);
    let (_, label) = newest(&h);
    let label = label.expect("placed where clicked");
    assert!(
        (label - kangal_core::DVec2::new(63.0, 31.0)).length() < 0.5,
        "{label}"
    );
}

#[test]
fn the_constraint_dialog_opens_with_selection_boxes_and_takes_an_axis() {
    use kangal_core::sketch::Ref;
    let mut h = harness();
    rectangle_sketch(&mut h);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    let right = h.state().session.cx.doc.sketch(sketch).unwrap().elements[1].id;

    // Nothing selected: the dialog opens with empty boxes.
    press(&mut h, "Constraints Defined in Dialog Box");
    h.get_by_label("Constraint Definition");
    h.get_by_label("First element");
    assert_eq!(h.get_all_by_label("No selection").count(), 3);

    // Pick the right side, then the H axis far from the rectangle.
    let side = on_xy(&h, 40.0, 10.0);
    click_at(&mut h, side);
    h.get_by_label(&format!("Line.{}", right.0));
    let axis = on_xy(&h, 80.0, 0.0);
    click_at(&mut h, axis);
    h.get_by_label("H Axis");

    // An angle to the axis.
    press(&mut h, "Angle");
    press(&mut h, "OK");
    let c = h
        .state()
        .session
        .cx
        .doc
        .sketch(sketch)
        .unwrap()
        .constraints
        .last()
        .unwrap()
        .clone();
    assert!(c.kind.refs().contains(&Ref::H_AXIS));
    assert!(c.kind.refs().contains(&Ref::curve(right)));
    assert!(c
        .kind
        .value()
        .is_some_and(|v| (v.abs() - std::f64::consts::FRAC_PI_2).abs() < 1e-6));
}

#[test]
fn sketch_tools_set_the_element_type() {
    use kangal_core::sketch::ElementRole;
    let mut h = harness();
    rectangle_sketch(&mut h);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    let role = |h: &Harness<'static, App>, i: usize| {
        h.state().session.cx.doc.sketch(sketch).unwrap().elements[i].role
    };

    // A selected side becomes construction geometry.
    let side = on_xy(&h, 40.0, 10.0);
    click_at(&mut h, side);
    press(&mut h, "Construction/Standard Element");
    assert_eq!(role(&h, 1), ElementRole::Construction);
    press(&mut h, "Construction/Standard Element");
    assert_eq!(role(&h, 1), ElementRole::Standard);

    // With nothing selected, Construction is the type of the next line;
    // the Axis tool still makes an axis (the palette has no axis type).
    let empty = on_xy(&h, 70.0, 40.0);
    click_at(&mut h, empty);
    assert!(h.query_by_label("Axis Element").is_none());
    press(&mut h, "Construction/Standard Element");
    menu(&mut h, "CREATE", "Axis");
    let (a, b) = (on_xy(&h, -10.0, -10.0), on_xy(&h, -10.0, 30.0));
    click_at(&mut h, a);
    click_at(&mut h, b);
    assert_eq!(role(&h, 4), ElementRole::Axis);
    press(&mut h, "Line");
    let (a, b) = (on_xy(&h, -20.0, -10.0), on_xy(&h, -20.0, 30.0));
    click_at(&mut h, a);
    click_at(&mut h, b);
    assert_eq!(role(&h, 5), ElementRole::Construction);
}

#[test]
fn sketch_solving_status_button_opens_a_read_only_report() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    // The corner snapped to the origin; the size is free. The tool is in
    // the INSPECT menu (Sketch Analysis has the large button).
    press(&mut h, "INSPECT");
    press(&mut h, "Sketch Solving Status");
    assert_eq!(h.state().session.active_id(), Some("sketch_status"));
    h.get_by_label("Under-Constrained");
    h.get_by_label("Degrees of freedom");
    h.get_by_label("Closed profiles");
    h.get_by_label("Open ends");
    // Rows of the generic dialog are read-only labels; OK closes it.
    press(&mut h, "OK");
    assert_eq!(h.state().session.active_id(), None);
    assert!(h.query_by_label("Under-Constrained").is_none());
}
