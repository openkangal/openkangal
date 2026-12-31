// SPDX-License-Identifier: AGPL-3.0-or-later
//! Notes on the faces of a part (docs/design/part-notes.md): sizes that are
//! measured, frames that are checked, a face that goes, and the file.

use crate::doc::{FeatureKind, HoleTolerance};
use crate::part_notes::frame_check::Wrong;
use crate::part_notes::{Eye, NoteKind};
use crate::parts::*;
use crate::session::{NoteState, Session};
use glam::DVec3;

/// A plate 100 x 60 x 10 with a corner at the origin.
fn plate() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 60.0));
    let sk = exit(&mut s);
    pad(&mut s, sk, 10.0);
    s
}

fn note_on(s: &mut Session, kind: &str, faces: &[DVec3], set: impl FnOnce(&mut Session)) {
    s.click_empty();
    run(s, "part_note");
    choose(s, "f_note_kind", kind);
    for p in faces {
        click_face(s, *p, false);
    }
    set(s);
    ok(s, "note");
}

fn typed(s: &mut Session, key: &'static str, text: &str) {
    s.set_field_text(key, text);
    assert_eq!(s.error, None, "{key}: {text}");
}

fn says(s: &Session) -> Vec<String> {
    s.part_notes().iter().map(|n| n.said.clone()).collect()
}

const TOP: DVec3 = DVec3::new(10.0, 10.0, 10.0);
const UNDER: DVec3 = DVec3::new(10.0, 10.0, 0.0);
const LEFT: DVec3 = DVec3::new(0.0, 30.0, 5.0);
const RIGHT: DVec3 = DVec3::new(100.0, 30.0, 5.0);
const FRONT: DVec3 = DVec3::new(50.0, 0.0, 5.0);

#[test]
fn a_size_is_measured_and_follows_the_part() {
    let mut s = plate();
    note_on(&mut s, "note_kind_size", &[LEFT, RIGHT], |s| {
        choose(s, "f_note_tolerance", "htol_deviations");
    });
    assert_eq!(says(&s), ["100 \u{b1}0.1"]);
    // The part is made 120 wide by a second pad on its side.
    let sk = sketch_on_face(&mut s, RIGHT);
    let (a, b) = (at(&s, v3(100.0, 0.0, 0.0)), at(&s, v3(100.0, 60.0, 10.0)));
    rectangle(&mut s, a.min(b), a.max(b));
    exit(&mut s);
    pad(&mut s, sk, 20.0);
    let kept = &s.part_notes()[0];
    // Its face is inside the solid now: told, not guessed.
    assert_eq!(kept.lost, Some("note_face_gone"));
    let from = Eye {
        to: DVec3::Z,
        right: DVec3::X,
        point: 0.2,
    };
    let lines = s.part_note_lines(from);
    assert!(!lines.is_empty());
    assert!(lines.iter().all(|l| l.state == NoteState::Lost));
    // Undo brings the face back, and the note with it.
    run(&mut s, "undo");
    assert_eq!(s.part_notes()[0].lost, None);
    assert_eq!(says(&reopen(&s)), ["100 \u{b1}0.1"]);
}

#[test]
fn a_bore_says_the_tolerance_of_its_hole() {
    let mut s = plate();
    let made = hole(&mut s, v3(30.0, 30.0, 10.0), |s| {
        length(s, "f_hole_diameter", 25.0);
        choose(s, "f_hole_extension", "lt_up_to_last");
    });
    let bore = v3(42.5, 30.0, 5.0);
    note_on(&mut s, "note_kind_size", &[bore], |_| ());
    assert_eq!(says(&s), ["\u{d8}25"]);
    s.cx.doc.checkpoint();
    let f = s.cx.doc.state.features.iter_mut().find(|f| f.id == made);
    let Some(FeatureKind::Hole(h)) = f.map(|f| &mut f.kind) else {
        panic!("no hole")
    };
    h.tolerance = Some(HoleTolerance::Class("H7".into()));
    s.refresh();
    assert_eq!(says(&s), ["\u{d8}25 H7"]);
    let shown = &s.part_notes()[0];
    assert!(shown.from_hole);
    let of = crate::part_notes::deviations(&shown.note.kind, 25.0);
    assert_eq!(of, Ok(Some((0.021, 0.0))));
    // The file holds what was chosen: nothing.
    let kept = &s.cx.doc.state.notes.notes[0].kind;
    assert!(matches!(kept, NoteKind::Size { class, .. } if class.is_empty()));
}

#[test]
fn a_frame_is_checked_against_the_datums_of_the_part() {
    let mut s = plate();
    hole(&mut s, v3(30.0, 30.0, 10.0), |s| {
        length(s, "f_hole_diameter", 25.0);
        choose(s, "f_hole_extension", "lt_up_to_last");
    });
    for (face, letter) in [(UNDER, "A"), (LEFT, "B"), (FRONT, "C")] {
        note_on(&mut s, "note_kind_datum", &[face], |s| {
            // The next free letter is offered.
            assert_eq!(s.field_text("f_note_letter"), letter);
        });
    }
    let bore = v3(42.5, 30.0, 5.0);
    let mut with = |datums: &str| {
        note_on(&mut s, "note_kind_frame", &[bore], |s| {
            choose(s, "f_note_characteristic", "drw_gdt_position");
            typed(s, "f_note_datums", datums);
        });
        s.part_notes().last().unwrap().wrong.clone()
    };
    assert_eq!(with("A B C"), []);
    // A holds the direction, not the place.
    assert_eq!(with("A"), [Wrong::NotHeld]);
    assert_eq!(with(""), [Wrong::OneNeedsDatum]);
    let missing = Wrong::UnknownLetter("D".into());
    assert!(with("A B D").contains(&missing));
}

#[test]
fn a_note_is_changed_hidden_and_deleted_from_the_list() {
    let mut s = plate();
    note_on(&mut s, "note_kind_text", &[TOP], |s| {
        typed(s, "f_note_text", "No burrs");
    });
    note_on(&mut s, "note_kind_roughness", &[TOP], |_| ());
    assert_eq!(says(&s), ["No burrs", "Ra 3.2"]);
    s.click_empty();
    run(&mut s, "part_note");
    assert_eq!(s.list_rows("f_note_list").len(), 2);
    let first = crate::command::FieldValue::List {
        rows: 0,
        selected: Some(0),
    };
    s.set_field("f_note_list", first);
    typed(&mut s, "f_note_text", "No sharp edges");
    flag(&mut s, "f_note_hidden", true);
    ok(&mut s, "changed");
    assert_eq!(says(&s), ["No sharp edges", "Ra 3.2"]);
    assert!(s.part_notes()[0].note.hidden);
    // Nothing chosen: OK has nothing to make.
    s.click_empty();
    run(&mut s, "part_note");
    assert!(try_ok(&mut s).is_err());
    s.cancel();
    s.click_empty();
    run(&mut s, "part_note");
    let second = crate::command::FieldValue::List {
        rows: 0,
        selected: Some(1),
    };
    s.set_field("f_note_list", second);
    s.press("f_note_delete");
    s.cancel();
    assert_eq!(says(&s), ["No sharp edges"]);
}

#[test]
fn only_the_notes_the_view_looks_at_can_be_shown() {
    let mut s = plate();
    note_on(&mut s, "note_kind_text", &[TOP], |s| {
        typed(s, "f_note_text", "No burrs");
        choose(s, "f_note_plane", "note_plane_xy");
        flag(s, "f_note_stays", true);
        flag(s, "f_note_facing", true);
    });
    assert!(s.part_notes()[0].note.stays);
    let seen = |s: &Session, to: DVec3, right: DVec3| {
        let point = 0.2;
        !s.part_note_lines(Eye { to, right, point }).is_empty()
    };
    assert!(seen(&s, DVec3::Z, DVec3::X));
    assert!(!seen(&s, -DVec3::Y, DVec3::X));
    // The rule alone is changed without a note.
    s.click_empty();
    run(&mut s, "part_note");
    flag(&mut s, "f_note_facing", false);
    ok(&mut s, "the rule");
    assert!(seen(&s, -DVec3::Y, DVec3::X));
}
