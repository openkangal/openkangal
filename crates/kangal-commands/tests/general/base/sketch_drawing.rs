// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawing with automatic constraints, quick constraints, element roles.

use super::*;

#[test]
fn drawing_adds_coincidences_and_smart_horizontal_vertical() {
    use crate::sketch::ConstraintKind;
    let mut s = Session::new();
    s.run("sketch");
    s.click(id_of(&s, "xy plane"), false);
    let sketch = s.cx.active_sketch.unwrap();
    let kinds = |s: &Session| -> Vec<ConstraintKind> {
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .iter()
            .map(|c| c.kind.clone())
            .collect()
    };

    // From near the origin to near the H axis: snapped onto the origin and
    // onto the axis, which makes it exactly horizontal; the Horizontal those
    // imply is not added.
    s.run("line");
    s.point(v(0.3, -0.2), 1.0);
    s.point(v(30.0, 0.6), 1.0);
    let l1 = elements(&s)[0];
    let (a, b) = line_ends(&s, l1);
    assert_eq!(a, DVec2::ZERO);
    assert_eq!(b.y, 0.0, "made exactly horizontal");
    assert_eq!(
        kinds(&s),
        vec![
            ConstraintKind::Coincident {
                a: Ref::start(l1),
                b: Ref::ORIGIN
            },
            ConstraintKind::Coincident {
                a: Ref::end(l1),
                b: Ref::H_AXIS
            },
        ]
    );

    // From the end of that line, almost vertical.
    s.run("line");
    s.point(v(30.2, 0.1), 1.0);
    s.point(v(30.5, 20.0), 1.0);
    let l2 = elements(&s)[1];
    let (a, b) = line_ends(&s, l2);
    assert_eq!(a, DVec2::new(30.0, 0.0));
    assert_eq!(b.x, 30.0);
    let k = kinds(&s);
    assert!(k.contains(&ConstraintKind::Coincident {
        a: Ref::start(l2),
        b: Ref::end(l1)
    }));
    assert!(k.contains(&ConstraintKind::Vertical {
        line: Ref::curve(l2)
    }));

    // A slanted line between two existing points: coincidences, no H/V.
    s.run("line");
    s.point(v(0.0, 0.2), 1.0);
    s.point(v(29.8, 20.1), 1.0);
    let l3 = elements(&s)[2];
    let k = kinds(&s);
    assert!(k.contains(&ConstraintKind::Coincident {
        a: Ref::start(l3),
        b: Ref::ORIGIN
    }));
    assert!(k.contains(&ConstraintKind::Coincident {
        a: Ref::end(l3),
        b: Ref::end(l2)
    }));
    assert_eq!(k.len(), 4 + 2);

    // A circle centred on a line end.
    s.run("circle");
    s.point(v(30.1, 19.9), 1.0);
    s.point(v(35.0, 20.0), 1.0);
    let c = elements(&s)[3];
    assert!(kinds(&s).contains(&ConstraintKind::Coincident {
        a: Ref::center(c),
        b: Ref::end(l2)
    }));
    // The triangle is anchored at the origin: only the two leg lengths
    // and the radius are free.
    assert_eq!(s.sketch_solved.as_ref().unwrap().dof, 3);

    // A rectangle drawn from the origin is anchored too: only its size
    // is free.
    let mut t = Session::new();
    t.run("sketch");
    t.click(id_of(&t, "xy plane"), false);
    t.run("rectangle");
    t.point(v(0.0, 0.0), 1.0);
    t.point(v(40.0, 20.0), 1.0);
    assert_eq!(t.sketch_solved.as_ref().unwrap().dof, 2);
}

#[test]
fn quick_constraint_and_contact_commands() {
    use crate::sketch::ConstraintKind;
    let mut s = Session::new();
    s.run("sketch");
    s.click(id_of(&s, "xy plane"), false);
    let sketch = s.cx.active_sketch.unwrap();
    let line = |s: &mut Session, a: (f64, f64), b: (f64, f64)| {
        s.run("line");
        s.point(v(a.0, a.1), 0.0);
        s.point(v(b.0, b.1), 0.0);
        *elements(s).last().unwrap()
    };
    let circle = |s: &mut Session, c: (f64, f64), r: f64| {
        s.run("circle");
        s.point(v(c.0, c.1), 0.0);
        s.point(v(c.0 + r, c.1), 0.0);
        *elements(s).last().unwrap()
    };
    let l1 = line(&mut s, (0.0, 0.0), (30.0, 0.0));
    let l2 = line(&mut s, (0.0, 10.0), (30.0, 10.0));
    let l3 = line(&mut s, (40.0, 0.0), (55.0, 20.0));
    let c1 = circle(&mut s, (70.0, 30.0), 5.0);
    let c2 = circle(&mut s, (90.0, 35.0), 3.0);
    let last = |s: &Session| {
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .last()
            .unwrap()
            .clone()
    };

    // One line, then a click on empty space: its length, shown there.
    assert!(s.run("constraint"));
    assert_eq!(s.prompt(), "Select the element to constrain");
    s.click_element(l1, false);
    assert_eq!(
        s.prompt(),
        "Select a second element, or click to place the dimension"
    );
    // Before the click, the dimension follows the cursor with its value.
    assert_eq!(s.dimension_preview(), None, "no cursor yet");
    s.hover(v(12.0, -5.0), 0.0);
    let (kind, at) = s.dimension_preview().expect("a preview");
    assert!(matches!(kind, ConstraintKind::Length { value, .. } if (value - 30.0).abs() < 1e-9));
    assert_eq!(at, v(12.0, -5.0));
    s.hover(v(15.0, -8.0), 0.0);
    assert_eq!(s.dimension_preview().unwrap().1, v(15.0, -8.0));
    s.point(v(15.0, -8.0), 0.0);
    assert_eq!(s.dimension_preview(), None, "placed");
    assert_eq!(s.active_id(), None);
    let c = last(&s);
    assert!(matches!(c.kind, ConstraintKind::Length { value, .. } if (value - 30.0).abs() < 1e-9));
    let at = c.label_point(s.cx.doc.sketch(sketch).unwrap()).unwrap();
    assert!(at.distance(v(15.0, -8.0)) < 1e-9, "{at}");

    // A circle selected first, then the command: its diameter (a full circle).
    s.click_element(c1, false);
    s.run("constraint");
    assert_eq!(
        s.prompt(),
        "Select a second element, or click to place the dimension"
    );
    s.point(v(80.0, 40.0), 0.0);
    assert!(
        matches!(last(&s).kind, ConstraintKind::Diameter { value, .. } if (value - 10.0).abs() < 1e-9)
    );

    // Two parallel lines: their distance, made at the second pick; its
    // value then follows the cursor and a click places it. A slanted
    // one: the angle.
    s.run("constraint");
    s.click_element(l1, false);
    s.click_element(l2, false);
    assert!(
        matches!(last(&s).kind, ConstraintKind::Distance { value, .. } if (value - 10.0).abs() < 1e-9)
    );
    assert_eq!(s.active_id(), Some("constraint"));
    assert_eq!(
        s.prompt(),
        "Click to place the dimension (Esc leaves it where it is)"
    );
    s.point(v(40.0, 5.0), 0.0);
    assert_eq!(s.active_id(), None);
    // Selection first, then the command: made at once, then placed.
    s.click_element(l1, false);
    s.click_element(l3, true);
    s.run("constraint");
    assert!(matches!(last(&s).kind, ConstraintKind::Angle { .. }));
    assert_eq!(s.active_id(), Some("constraint"));
    s.point(v(5.0, 5.0), 0.0);
    assert_eq!(s.active_id(), None);

    // Contact: a line end onto a circle, a line tangent to a circle, two
    // circles concentric.
    s.run("contact");
    s.click_point(Ref::end(l3), false);
    s.click_element(c1, false);
    assert!(matches!(last(&s).kind, ConstraintKind::Coincident { .. }));
    s.run("contact");
    s.click_element(l2, false);
    s.click_element(c2, false);
    assert!(matches!(last(&s).kind, ConstraintKind::Tangent { .. }));
    s.run("contact");
    s.click_element(c1, false);
    s.click_element(c2, false);
    assert!(matches!(last(&s).kind, ConstraintKind::Concentric { .. }));
    let n = s.cx.doc.sketch(sketch).unwrap().constraints.len();
    // Two lines in contact are collinear (as Contact makes them);
    // undone here, the two are kept parallel above.
    s.run("contact");
    s.click_element(l1, false);
    s.click_element(l2, false);
    assert_eq!(s.active_id(), None);
    assert!(matches!(last(&s).kind, ConstraintKind::Coincident { .. }));
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.sketch(sketch).unwrap().constraints.len(), n);

    // Relative to the axes: a line end's distance from the V axis; an axis
    // alone gives nothing to dimension.
    s.click_empty();
    s.run("constraint");
    s.click_point(Ref::V_AXIS, false);
    s.point(v(-5.0, 5.0), 0.0);
    assert_eq!(s.active_id(), Some("constraint"), "no length for an axis");
    s.cancel();
    s.run("constraint");
    s.click_point(Ref::end(l3), false);
    s.click_point(Ref::V_AXIS, false);
    let c = last(&s);
    assert!(
        matches!(c.kind, ConstraintKind::Distance { value, .. } if (value - line_ends(&s, l3).1.x.abs()).abs() < 1e-9)
    );

    // Everything holds after solving.
    let solved = s.sketch_solved.clone().unwrap();
    assert_ne!(
        solved.status,
        kangal_solve::Status::Inconsistent,
        "{solved:?}"
    );
}

#[test]
fn construction_elements_and_the_axis_stay_out_of_the_profile() {
    use crate::sketch::ElementRole;
    let mut s = Session::new();
    sketch_rectangle(&mut s);
    let sketch = id_of(&s, "Sketch.1");
    s.activate(sketch);
    let role =
        |s: &Session, id: ElementId| s.cx.doc.sketch(sketch).unwrap().element(id).unwrap().role;
    assert_eq!(s.checked("element_toggle"), Some(false));

    // Construction mode: a diagonal drawn now is construction geometry.
    s.click_empty();
    assert!(s.run("element_toggle"));
    assert_eq!(s.checked("element_toggle"), Some(true));
    s.run("line");
    s.point(v(0.0, 0.0), 0.5);
    s.point(v(40.0, 20.0), 0.5);
    let diagonal = *elements(&s).last().unwrap();
    assert_eq!(role(&s, diagonal), ElementRole::Construction);
    s.run("exit_sketch");
    s.run("pad");
    s.ok();
    let pad = id_of(&s, "Pad.1");
    assert_eq!(
        s.cx.build.shape(pad).unwrap().solid.faces.len(),
        6,
        "the diagonal is not part of the profile"
    );

    // A selected side turned into construction opens the profile; undo.
    s.activate(sketch);
    let ids = elements(&s);
    s.click_element(ids[1], false);
    s.run("element_toggle");
    assert_eq!(role(&s, ids[1]), ElementRole::Construction);
    assert_eq!(
        s.checked("element_toggle"),
        Some(true),
        "the selected side is construction"
    );
    s.run("exit_sketch");
    assert!(s.cx.build.errors.iter().any(|e| e.0 == pad));
    s.run("undo");
    assert!(s.cx.build.errors.is_empty());

    // An axis is made only by the Axis command, whatever the palette says
    // (Construction is still on); one axis per sketch. There is no axis
    // toggle in the palette.
    s.activate(sketch);
    s.click_empty();
    assert!(!s.run("element_axis"), "no axis toggle");
    assert_eq!(s.checked("element_axis"), None);
    assert_eq!(s.checked("element_toggle"), Some(true));
    s.run("axis");
    s.point(v(-10.0, -10.0), 0.0);
    s.point(v(-10.0, 30.0), 0.0);
    let axis1 = *elements(&s).last().unwrap();
    assert_eq!(role(&s, axis1), ElementRole::Axis);
    s.run("element_toggle");
    s.run("axis");
    s.point(v(-20.0, -10.0), 0.0);
    s.point(v(-20.0, 30.0), 0.0);
    let axis2 = *elements(&s).last().unwrap();
    assert_eq!(role(&s, axis2), ElementRole::Axis);
    assert_eq!(
        role(&s, axis1),
        ElementRole::Construction,
        "the old axis gave way"
    );
    // A line is never an axis, in either palette type.
    for (toggle, expected) in [
        ("element_standard", ElementRole::Standard),
        ("element_construction", ElementRole::Construction),
        ("element_toggle", ElementRole::Standard),
    ] {
        s.run(toggle);
        s.run("line");
        s.point(v(60.0, -10.0), 0.0);
        s.point(v(60.0, 30.0), 0.0);
        let line = *elements(&s).last().unwrap();
        assert_eq!(role(&s, line), expected, "{toggle}");
    }
    assert_eq!(role(&s, axis2), ElementRole::Axis, "the axis stays");
    s.run("element_standard");
    assert_eq!(s.checked("element_toggle"), Some(false));

    // Roles are saved.
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    let sk = t.cx.doc.sketch(sketch).unwrap();
    assert_eq!(sk.element(axis2).unwrap().role, ElementRole::Axis);
    assert_eq!(
        sk.element(diagonal).unwrap().role,
        ElementRole::Construction
    );
}

#[test]
fn refused_constraint_and_drag_events_say_why_with_an_i18n_key() {
    let mut s = Session::new();
    sketch_rectangle(&mut s);
    let sketch = id_of(&s, "Sketch.1");
    s.activate(sketch);
    let first = s.cx.doc.sketch(sketch).unwrap().constraints[0].id;
    // A constraint without a value opens with its elements.
    assert_eq!(s.try_edit_constraint(first), Ok(()));
    assert!(s.dialog().unwrap().iter().all(|f| f.key != "f_value"));
    s.cancel();
    // A set held together has no definition.
    for id in elements(&s).into_iter().take(2) {
        s.click_element(id, true);
    }
    assert!(s.run("fix_together"));
    if s.active_id().is_some() {
        s.ok();
    }
    let held = s.cx.doc.sketch(sketch).unwrap().constraints.last().unwrap();
    assert!(matches!(
        held.kind,
        crate::sketch::ConstraintKind::FixTogether { .. }
    ));
    let held = held.id;
    let r = s.try_edit_constraint(held).unwrap_err();
    assert_eq!(r.key, "refuse_not_a_dimension");
    assert_eq!(s.active_id(), None);
    s.click_empty();
    assert!(s.run("undo"));
    // Selecting a constraint works while no command runs ...
    assert_eq!(s.try_click_constraint(first, false), Ok(()));
    // ... and is refused while one does.
    assert!(s.run("line"));
    let r = s.try_click_constraint(first, false).unwrap_err();
    assert_eq!(r.key, "refuse_constraint_while_command");
    // A drag the running command does not take names the command; with
    // no command running it points at the sketch drag.
    let r = s.try_command_drag_start(v(5.0, 5.0), 0.5).unwrap_err();
    assert_eq!((r.key, r.command), ("refuse_drag_not_taken", Some("line")));
    let text = r.text(Lang::En);
    assert!(text.starts_with("'line' does not take this drag"), "{text}");
    assert!(
        r.text(Lang::Tr).starts_with("'line'"),
        "the id fills the {{}}"
    );
    s.cancel();
    let r = s.try_command_drag_start(v(5.0, 5.0), 0.5).unwrap_err();
    assert_eq!(r.key, "refuse_drag_no_command");
    // A dimension is edited.
    s.click_empty();
    assert!(s.run("constraint"));
    let ids = elements(&s);
    s.click_point(Ref::end(ids[0]), false);
    s.click_point(Ref::V_AXIS, false);
    let dim =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .last()
            .unwrap()
            .id;
    assert_eq!(s.try_edit_constraint(dim), Ok(()));
    assert_eq!(s.active_id(), Some("dimension_edit"));
}

#[test]
fn the_element_toggle_flips_the_type_and_the_old_ids_set_it() {
    use crate::sketch::ElementRole;
    let mut s = Session::new();
    sketch_rectangle(&mut s);
    let sketch = id_of(&s, "Sketch.1");
    s.activate(sketch);
    s.click_empty();
    // One toggle: off is Standard, on is Construction; each click flips.
    assert_eq!(s.checked("element_toggle"), Some(false));
    s.run("element_toggle");
    assert_eq!(s.cx.element_mode, ElementRole::Construction);
    assert_eq!(s.checked("element_toggle"), Some(true));
    s.run("element_toggle");
    assert_eq!(s.cx.element_mode, ElementRole::Standard);
    // The old ids are accepted and set the type, whatever it was.
    assert!(s.enabled("element_construction") && s.enabled("element_standard"));
    for _ in 0..2 {
        assert!(s.run("element_construction"));
        assert_eq!(s.cx.element_mode, ElementRole::Construction);
    }
    assert!(s.run("element_standard"));
    assert_eq!(s.cx.element_mode, ElementRole::Standard);
    // Neither old id is a command of its own.
    assert!(crate::workbench::command_info("element_standard").is_none());
    assert!(crate::workbench::command_info("element_construction").is_none());
    // With elements selected the toggle turns them; mixed ones go to
    // Construction first.
    let ids = elements(&s);
    let role =
        |s: &Session, id: ElementId| s.cx.doc.sketch(sketch).unwrap().element(id).unwrap().role;
    s.click_element(ids[0], false);
    s.click_element(ids[1], true);
    s.run("element_toggle");
    assert_eq!(role(&s, ids[0]), ElementRole::Construction);
    assert_eq!(role(&s, ids[1]), ElementRole::Construction);
    assert_eq!(s.checked("element_toggle"), Some(true));
    s.run("element_toggle");
    assert_eq!(role(&s, ids[0]), ElementRole::Standard);
    assert_eq!(s.checked("element_toggle"), Some(false));
    assert_eq!(s.cx.element_mode, ElementRole::Standard, "mode untouched");
    // Outside the Sketcher it is not available.
    s.run("exit_sketch");
    assert!(!s.enabled("element_toggle") && !s.enabled("element_standard"));
}
