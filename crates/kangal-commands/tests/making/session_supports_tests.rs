// SPDX-License-Identifier: AGPL-3.0-or-later
//! Best Way Up and Supports, driven through the session like a user
//! (docs/design/additive.md).

use crate::command::FieldValue;
use crate::doc::FeatureKind;
use crate::parts;
use crate::session::Session;
use crate::steps::*;
use glam::DVec3;

/// A plate at z = 6 to 8 on a leg at each end, 20 apart.
fn table() -> Session {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (30.0, 10.0)], "pad", 8.0, false);
    from_rectangle(&mut s, [(5.0, -5.0), (25.0, 15.0)], "pocket", 6.0, true);
    s
}

fn kept(s: &Session) -> usize {
    let all = s.cx.doc.state.features.iter();
    all.filter(|f| matches!(f.kind, FeatureKind::Implicit(_)))
        .count()
}

#[test]
fn an_empty_part_opens_both_without_an_error() {
    let mut s = Session::new();
    for id in ["make_way_up", "make_supports"] {
        assert!(s.run(id), "{id}");
        assert_eq!(s.error, None);
        s.ok();
        assert_eq!((s.active_id(), s.error), (None, None), "{id}");
    }
}

#[test]
fn a_ledge_gets_supports_as_a_body_of_its_own() {
    let mut s = table();
    let depth = s.cx.doc.undo_depth();
    assert!(s.run("make_supports"));
    for form in 0..3 {
        let options = &[];
        let selected = form;
        s.set_field("f_make_sup_form", FieldValue::Choice { options, selected });
        s.press("f_make_sup_show");
        assert_eq!(s.error, None);
        assert!(
            s.field_text("f_make_facts").contains("touching"),
            "{}",
            s.field_text("f_make_note")
        );
    }
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!((kept(&s), s.cx.doc.undo_depth()), (1, depth + 1));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!(s.run("undo"));
    assert_eq!(kept(&s), 0);
}

#[test]
fn the_best_way_up_goes_on_to_the_supports() {
    let mut s = table();
    assert!(s.run("make_way_up"));
    assert!(s.list_rows("f_make_up_found").len() > 5);
    let depth = s.cx.doc.undo_depth();
    s.ok();
    assert_eq!(s.active_id(), Some("make_supports"));
    assert_eq!(s.cx.doc.undo_depth(), depth);
    // Upside down it hangs nowhere, and that is said.
    let up = row_of(&s, "f_make_ups", "-Z").expect("the head is flat");
    choose(&mut s, "f_make_ups", up);
    s.ok();
    assert_eq!(s.error, Some("err_make_sup_none"));
    assert_eq!(kept(&s), 0);
    s.cancel();
    // 3D Printing stands the part as it was chosen last.
    assert!(s.run("make_printing"));
    assert!(!s.list_rows("f_make_ups").is_empty());
    s.cancel();
}

/// The only body with supports: how they were made.
fn recipe(s: &Session) -> &crate::implicit::SupportRecipe {
    let mut all = s.cx.doc.state.features.iter();
    let own = all.find_map(|f| match &f.kind {
        FeatureKind::Implicit(own) => own.support.as_ref(),
        _ => None,
    });
    own.expect("they keep how they were made")
}

/// Does an update say that the supports are older than the part?
fn old(s: &Session) -> bool {
    s.cx.build.errors.iter().any(|e| e.1 == "warn_sup_old")
}

#[test]
fn supports_open_again_and_know_an_older_part() {
    let mut s = table();
    assert!(s.run("make_supports"));
    s.set_field("f_make_sup_pitch", FieldValue::Length(4.0));
    s.set_field("f_make_sup_above", FieldValue::Length(0.25));
    parts::ok(&mut s, "supports");
    assert_eq!((recipe(&s).pitch, recipe(&s).above), (4.0, 0.25));
    assert!(!old(&s));
    // The part gets longer by a pad of its own.
    from_rectangle(&mut s, [(40.0, 0.0), (45.0, 10.0)], "pad", 8.0, false);
    assert!(old(&s));
    // Opened as they were; OK makes them again.
    let id = parts::id(&s, "Supports.1");
    s.activate(id);
    assert_eq!(s.active_id(), Some("make_supports"));
    let pitch = parts::row(&s, "f_make_sup_pitch");
    assert_eq!(pitch, FieldValue::Length(4.0));
    parts::ok(&mut s, "the same again");
    assert!(!old(&s));
    assert_eq!(kept(&s), 1);
}

#[test]
fn a_face_kept_free_is_left_and_a_mark_brings_its_support_back() {
    let mut s = table();
    assert!(s.run("make_supports"));
    let under = DVec3::new(15.0, 5.0, 6.0);
    parts::activate_box(&mut s, "f_make_sup_free");
    parts::click_face(&mut s, under, false);
    assert!(parts::slot(&s, "f_make_sup_free").is_some());
    s.press("f_make_sup_show");
    let said = s.field_text("f_make_facts");
    assert!(said.contains("no supports are needed"), "{said}");
    // Put back by hand, on a place of the face.
    parts::choose(&mut s, "f_make_sup_mark_kind", "make_mark_add");
    parts::choose(&mut s, "f_make_sup_mark_where", "make_mark_round");
    parts::length(&mut s, "f_make_sup_mark_radius", 3.0);
    parts::activate_box(&mut s, "f_make_sup_mark");
    parts::click_face(&mut s, under, false);
    assert_eq!(s.error, None);
    assert_eq!(s.list_rows("f_make_sup_marks").len(), 1);
    s.press("f_make_sup_show");
    let said = s.field_text("f_make_facts");
    assert!(said.contains("touching"), "{said}");
    parts::ok(&mut s, "supports");
    let made = recipe(&s);
    assert_eq!((made.keep_free.len(), made.marks.len()), (1, 1));
    assert!(made.marks[0].add && made.marks[0].spot.is_some());
}

#[test]
fn a_clean_face_turns_the_part_on_its_side() {
    let mut s = table();
    assert!(s.run("make_way_up"));
    // The head lies down best; kept clean it must not.
    assert_eq!(row_of(&s, "f_make_up_found", "-Z"), Some(0));
    parts::activate_box(&mut s, "f_make_up_clean");
    parts::click_face(&mut s, DVec3::new(15.0, 5.0, 8.0), false);
    assert_eq!(s.error, None);
    assert_ne!(row_of(&s, "f_make_up_found", "-Z"), Some(0));
    s.cancel();
}
