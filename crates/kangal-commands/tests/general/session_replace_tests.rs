// SPDX-License-Identifier: AGPL-3.0-or-later
//! Replace and the exclusive parents of Delete, driven through the session
//! like a user (docs/design/features.md §15).

use crate::command::FieldValue;
use crate::parts::*;
use crate::session::Session;

/// A 100 x 60 x 10 plate (Sketch.1, Pad.1) and a circle of radius 20
/// (Sketch.2) beside it on the xy plane.
fn plate_and_circle() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 60.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 10.0);
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(50.0, 30.0), 20.0);
    exit(&mut s);
    s
}

fn part_volume(s: &Session) -> f64 {
    let part = id(s, "PartBody");
    assert_valid(s, part);
    volume(s, part)
}

const DISC: f64 = std::f64::consts::PI * 400.0 * 10.0;

#[test]
fn another_sketch_becomes_the_profile_of_a_pad() {
    let mut s = plate_and_circle();
    click_named(&mut s, "Sketch.1");
    run(&mut s, "replace");
    s.ok();
    assert_eq!(s.error, Some("err_replace_no_new"));
    click_named(&mut s, "Sketch.2");
    assert_eq!(s.list_rows("f_replace_users").len(), 1);
    flag(&mut s, "f_replace_delete", true);
    ok(&mut s, "replace");
    assert!(rel_close(part_volume(&s), DISC, 1e-6));
    assert_eq!(try_id(&s, "Sketch.1"), None, "the old sketch is deleted");
    run(&mut s, "undo");
    assert!(rel_close(part_volume(&s), 60000.0, 1e-9));
}

#[test]
fn a_sketch_moves_from_a_plane_to_a_face() {
    let mut s = plate_and_circle();
    let sketch = id(&s, "Sketch.2");
    pad(&mut s, sketch, 25.0);
    // The disc stands on the xy plane, 15 above the plate.
    assert!(rel_close(part_volume(&s), 60000.0 + DISC * 1.5, 1e-6));
    // Only Sketch.2 may move: the plate is made from Sketch.1, which the
    // new element, its top face, is behind.
    s.click_empty();
    run(&mut s, "replace");
    click_named(&mut s, "xy plane");
    click_face(&mut s, v3(5.0, 5.0, 10.0), false);
    assert_eq!(s.list_rows("f_replace_users").len(), 1);
    ok(&mut s, "replace");
    assert_eq!(errors(&s), Vec::new());
    assert!(rel_close(part_volume(&s), 60000.0 + DISC * 2.5, 1e-6));
}

#[test]
fn what_does_not_fit_names_the_feature() {
    let mut s = plate_and_circle();
    click_named(&mut s, "Sketch.1");
    run(&mut s, "replace");
    click_face(&mut s, v3(5.0, 5.0, 10.0), false);
    s.ok();
    assert!(s.error.is_some());
    assert!(note(&s, "f_replace_state").is_some());
    // The same element twice.
    click_named(&mut s, "Sketch.1");
    s.ok();
    assert_eq!(s.error, Some("err_replace_same"));
}

#[test]
fn a_pad_takes_its_own_sketch_along_when_asked() {
    for (parents, left) in [(false, true), (true, false)] {
        let mut s = plate_and_circle();
        let sketch = id(&s, "Sketch.2");
        pad(&mut s, sketch, 25.0);
        click_named(&mut s, "Pad.2");
        run(&mut s, "delete");
        assert_eq!(s.list_rows("f_delete_parents_list").len(), 1);
        s.set_field("f_delete_parents", FieldValue::Bool(parents));
        ok(&mut s, "delete");
        assert_eq!(try_id(&s, "Sketch.2").is_some(), left);
        assert!(try_id(&s, "Sketch.1").is_some());
    }
}

#[test]
fn a_number_never_becomes_another_curve() {
    // A plate with one edge rounded: the fillet names the sides that lines
    // of Sketch.1 made.
    let plate = |corner: (f64, f64), opposite: (f64, f64)| {
        let mut s = Session::new();
        sketch_on(&mut s, "xy plane");
        rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 60.0));
        let sketch = exit(&mut s);
        pad(&mut s, sketch, 10.0);
        fillet(&mut s, &[v3(100.0, 60.0, 5.0)], 5.0).expect("one corner is rounded");
        sketch_on(&mut s, "xy plane");
        let (a, b) = (corner, opposite);
        rectangle(&mut s, v2(a.0, a.1), v2(b.0, b.1));
        exit(&mut s);
        click_named(&mut s, "Sketch.1");
        run(&mut s, "replace");
        click_named(&mut s, "Sketch.2");
        s
    };
    let cut = (4.0 - std::f64::consts::PI) * 25.0 / 4.0 * 10.0;
    // Drawn the same way round: the same corner is rounded again.
    let mut s = plate((0.0, 0.0), (140.0, 80.0));
    ok(&mut s, "replace");
    assert_eq!(errors(&s), Vec::new());
    assert!(rel_close(part_volume(&s), 112000.0 - cut, 1e-6));
    click_face(
        &mut s,
        v3(138.0, 80.0 - 5.0 + (25.0f64 - 9.0).sqrt(), 5.0),
        false,
    );
    // A circle has no such curves: the fillet is named, nothing changes.
    let mut s = plate_and_circle();
    s.click_empty();
    fillet(&mut s, &[v3(100.0, 60.0, 5.0)], 5.0).expect("one corner is rounded");
    let before = part_volume(&s);
    click_named(&mut s, "Sketch.1");
    run(&mut s, "replace");
    click_named(&mut s, "Sketch.2");
    s.ok();
    assert_eq!(s.error, Some("err_replace_curves"));
    let why = note(&s, "f_replace_state").expect("the note says why");
    assert!(why.contains("EdgeFillet.1"), "{why}");
    s.cancel();
    assert!(rel_close(part_volume(&s), before, 1e-12));
}
