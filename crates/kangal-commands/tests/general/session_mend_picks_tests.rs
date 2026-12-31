// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mend Lost Picks, driven through the session like a user
//! (docs/design/naming.md, "Lost picks, mended").

use crate::command::{FieldValue, RowSign};
use crate::parts::*;
use crate::session::Session;

/// A 100 x 60 x 10 plate with a rounded and a cut corner, whose rectangle is
/// then drawn anew, 110 long: no curve of it is the old one.
fn drawn_anew() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 60.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 10.0);
    fillet(&mut s, &[v3(100.0, 60.0, 5.0)], 5.0).expect("one corner is rounded");
    chamfer(&mut s, &[v3(0.0, 0.0, 5.0)], 5.0).expect("one corner is cut");
    s.activate(sketch);
    s.cx.doc.checkpoint();
    let drawn = s.cx.doc.sketch_mut(sketch).unwrap();
    drawn.elements.clear();
    drawn.constraints.clear();
    s.refresh();
    rectangle(&mut s, v2(0.0, 0.0), v2(110.0, 60.0));
    exit(&mut s);
    assert_eq!(s.failed_features(), vec![id(&s, "EdgeFillet.1")]);
    s
}

/// The longer plate with both corners worked again.
fn assert_mended(s: &Session) {
    assert_eq!(errors(s), Vec::new());
    let part = id(s, "PartBody");
    assert_valid(s, part);
    let round = (4.0 - std::f64::consts::PI) * 25.0 / 4.0 * 10.0;
    assert_volume(s, part, 66000.0 - round - 125.0, 1e-6);
}

fn signs(s: &Session) -> Vec<Option<RowSign>> {
    let rows = s.list_rows("f_mend_lost").len();
    (0..rows)
        .map(|row| s.list_sign("f_mend_lost", row))
        .collect()
}

#[test]
fn a_sketch_drawn_anew_is_mended_with_one_ok() {
    let mut s = drawn_anew();
    assert!(s.update_diagnosis().is_some());
    assert!(s.diagnosis_mend());
    assert!(s.update_diagnosis().is_none());
    assert_eq!(s.active_id(), Some("mend_picks"));
    assert_eq!(signs(&s), [Some(RowSign::Good); 2]);
    assert!(slot(&s, "f_mend_new").is_some());
    ok(&mut s, "mend_picks");
    assert_mended(&s);
    assert!(!s.enabled("mend_picks"));
    // One step: both are lost again.
    run(&mut s, "undo");
    assert_eq!(s.failed_features(), vec![id(&s, "EdgeFillet.1")]);
}

#[test]
fn a_pick_left_out_stays_as_it_is() {
    let mut s = drawn_anew();
    run(&mut s, "mend_picks");
    let empty = FieldValue::Slot {
        filled: None,
        active: true,
    };
    s.set_field("f_mend_new", empty);
    assert_eq!(signs(&s), [Some(RowSign::Warning), Some(RowSign::Good)]);
    ok(&mut s, "mend_picks");
    assert_eq!(s.failed_features(), vec![id(&s, "EdgeFillet.1")]);
    run(&mut s, "mend_picks");
    assert_eq!(s.list_rows("f_mend_lost").len(), 1, "the other is mended");
}

#[test]
fn after_reopening_what_is_not_certain_is_asked() {
    let mut s = reopen(&drawn_anew());
    s.diagnosis_close();
    run(&mut s, "mend_picks");
    // The corner at the origin is where it was; the other one is 10 away, and
    // so is no less like it than three more.
    assert_eq!(signs(&s), [Some(RowSign::Warning), Some(RowSign::Good)]);
    click_face(&mut s, v3(50.0, 30.0, 10.0), false);
    assert_eq!(s.error, Some("err_mend_kind"));
    click_edge(&mut s, v3(110.0, 60.0, 5.0), false);
    assert_eq!(signs(&s), [Some(RowSign::Good); 2]);
    ok(&mut s, "mend_picks");
    assert_mended(&s);
}
