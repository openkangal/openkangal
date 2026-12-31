// SPDX-License-Identifier: AGPL-3.0-or-later
//! Over-constrained lines and Sketch Solving Status.

use super::*;

#[test]
fn a_line_asked_to_be_horizontal_and_vertical_is_reported_and_nothing_moves() {
    use crate::constrain::ElementStatus;
    use crate::sketch::ConstraintKind;
    use kangal_solve::Status;
    let mut s = Session::new();
    sketch_rectangle(&mut s);
    let sketch = id_of(&s, "Sketch.1");
    s.activate(sketch);
    let ids = elements(&s);
    let before = s.cx.doc.sketch(sketch).unwrap().elements.clone();
    let count = s.cx.doc.sketch(sketch).unwrap().constraints.len();
    assert_eq!(s.sketch_solved.as_ref().unwrap().status, Status::Under);

    // The bottom side is horizontal already; vertical too would be a point.
    s.click_element(ids[0], false);
    constraint_dialog(&mut s, "c_vertical", true);
    let sk = s.cx.doc.sketch(sketch).unwrap();
    assert_eq!(sk.constraints.len(), count + 1);
    let new = sk.constraints.last().unwrap().id;
    assert!(matches!(
        sk.constraints.last().unwrap().kind,
        ConstraintKind::Vertical { .. }
    ));
    let solved = s.sketch_solved.clone().unwrap();
    assert_eq!(solved.status, Status::Inconsistent, "{solved:?}");
    assert!(solved.conflicting.contains(&new));
    assert_eq!(solved.element(ids[0]), Some(ElementStatus::Inconsistent));
    assert_eq!(
        s.cx.doc.sketch(sketch).unwrap().elements,
        before,
        "the collapsed solution is not written back"
    );

    // Undo removes the constraint and the sketch is fine again.
    s.run("undo");
    assert_eq!(s.cx.doc.sketch(sketch).unwrap().constraints.len(), count);
    assert_eq!(s.sketch_solved.as_ref().unwrap().status, Status::Under);
    assert_eq!(s.cx.doc.sketch(sketch).unwrap().elements, before);
}

/// The value of a read-only row of the open dialog.
fn row(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("a dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

#[test]
fn sketch_status_reports_a_snapshot_and_closes_with_ok_or_cancel() {
    let mut s = Session::new();
    sketch_rectangle(&mut s);
    let sketch = id_of(&s, "Sketch.1");
    assert!(!s.run("sketch_status"), "only in the Sketcher");
    s.activate(sketch);
    let modified = s.cx.doc.is_modified();
    assert!(s.run("sketch_status"));
    assert_eq!(s.active_id(), Some("sketch_status"));
    assert!(s.request().dialog);
    assert_eq!(row(&s, "f_status"), FieldValue::Info("status_under"));
    assert_eq!(row(&s, "f_dof"), FieldValue::Count(2));
    assert_eq!(row(&s, "f_redundant"), FieldValue::Count(0));
    assert_eq!(row(&s, "f_conflicting"), FieldValue::Count(0));
    assert_eq!(row(&s, "f_closed_profiles"), FieldValue::Count(1));
    assert_eq!(row(&s, "f_open_ends"), FieldValue::Count(0));
    s.ok();
    assert_eq!(s.active_id(), None);
    assert_eq!(s.cx.doc.is_modified(), modified, "read-only");

    // Dimension it fully: iso.
    let ids = elements(&s);
    s.click_element(ids[0], false);
    constraint_dialog(&mut s, "c_length", true);
    s.click_element(ids[1], false);
    constraint_dialog(&mut s, "c_length", true);
    assert!(s.run("sketch_status"));
    assert_eq!(row(&s, "f_status"), FieldValue::Info("status_iso"));
    assert_eq!(row(&s, "f_dof"), FieldValue::Count(0));
    s.cancel();
    assert_eq!(s.active_id(), None);

    // A conflict is counted.
    s.click_element(ids[0], false);
    constraint_dialog(&mut s, "c_vertical", true);
    assert!(s.run("sketch_status"));
    assert_eq!(row(&s, "f_status"), FieldValue::Info("status_inconsistent"));
    assert!(matches!(row(&s, "f_conflicting"), FieldValue::Count(n) if n > 0));
    s.ok();

    // Deleting the open side's partner leaves an open profile.
    s.run("undo");
    s.click_element(ids[2], false);
    s.run("delete");
    assert!(s.run("sketch_status"));
    assert_eq!(row(&s, "f_closed_profiles"), FieldValue::Count(0));
    assert_eq!(row(&s, "f_open_ends"), FieldValue::Count(2));
    s.ok();
}
