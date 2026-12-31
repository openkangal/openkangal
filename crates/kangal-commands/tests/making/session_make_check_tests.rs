// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks of the processes, driven through the session like a user
//! (docs/design/manufacturability.md).

use crate::command::{FieldValue, SelItem};
use crate::doc::{FeatureKind, Reference};
use crate::naming::SubName;
use crate::session::Session;
use crate::steps::*;

/// 80 x 60 x 30 with a square pocket 20 deep, open at the bottom (z = 0).
fn pocketed() -> Session {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (80.0, 60.0)], "pad", 30.0, false);
    from_rectangle(&mut s, [(20.0, 15.0), (60.0, 45.0)], "pocket", 20.0, true);
    assert!((volume(&s) - (80.0 * 60.0 * 30.0 - 40.0 * 30.0 * 20.0)).abs() < 1e-6);
    s
}

fn kinds(s: &Session) -> Vec<&'static str> {
    let all = s.cx.doc.state.features.iter();
    all.map(|f| f.kind.tag()).collect()
}

#[test]
fn an_empty_part_opens_the_dialog_without_an_error() {
    let mut s = Session::new();
    for id in [
        "make_check",
        "make_machining",
        "make_printing",
        "make_moulding",
    ] {
        assert!(s.run(id), "{id}");
        assert_eq!(s.error, None);
        assert_eq!(s.active_id(), Some(id));
        s.ok();
        assert!(s.active_id().is_none());
    }
}

#[test]
fn a_sharp_pocket_is_rounded_by_a_click() {
    let mut s = pocketed();
    let before = (volume(&s), s.cx.doc.undo_depth());
    assert!(s.run("make_machining"));
    // The faces with findings are coloured until one is chosen.
    finding(&mut s, "Sharp inner corner");
    let lit = s.cx.held.iter();
    let edges = lit.filter(|i| {
        matches!(
            i,
            SelItem::Sub {
                name: SubName::Edge(_),
                ..
            }
        )
    });
    assert_eq!(edges.count(), 4);
    assert!(!s.field_text("f_make_why").is_empty());
    assert!(s.field_text("f_make_proposed").starts_with("Round 4 edges"));
    // The user wants more than what is proposed.
    s.set_field("f_make_length", FieldValue::Length(5.0));
    s.press("f_make_do");
    assert_eq!(s.error, None);
    assert_eq!(row_of(&s, "f_make_found", "Sharp inner corner"), None);
    assert_eq!(s.cx.doc.undo_depth(), before.1 + 1);
    let filled = 4.0 * (25.0 - 0.25 * std::f64::consts::PI * 25.0) * 20.0;
    assert!((volume(&s) - before.0 - filled).abs() < 0.05 * filled);
    s.ok();
    assert!(s.run("undo"));
    assert!((volume(&s) - before.0).abs() < 1e-6);
}

#[test]
fn a_change_that_would_break_the_part_is_refused_and_changes_nothing() {
    let mut s = pocketed();
    assert!(s.run("make_machining"));
    finding(&mut s, "Sharp inner corner");
    let (count, depth) = (kinds(&s).len(), s.cx.doc.undo_depth());
    // Wider than the pocket.
    s.set_field("f_make_length", FieldValue::Length(40.0));
    s.press("f_make_do");
    assert_eq!(s.error, Some("err_make_fails"));
    assert_eq!((kinds(&s).len(), s.cx.doc.undo_depth()), (count, depth));
    assert_eq!(s.active_id(), Some("make_machining"));
}

#[test]
fn a_value_of_the_shop_typed_into_the_check_counts_at_once_and_is_kept() {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (80.0, 60.0)], "pad", 1.0, false);
    assert!(s.run("make_machining"));
    let thin = |s: &Session| row_of(s, "f_make_found", "Thin ").is_some();
    assert!(!thin(&s), "1 mm of metal will do");
    let cell = "f_make_limits[Thinnest wall in metal, Value]";
    s.set_field_text(cell, "1.5");
    assert_eq!(s.error, None);
    assert!(thin(&s));
    s.ok();
    assert!(s.run("make_machining"));
    assert!(thin(&s), "the shop is the user's, not the dialog's");
    s.set_field_text(cell, "-1");
    assert_eq!(s.error, Some("err_make_range"));
}

#[test]
fn a_table_is_printed_better_on_its_head() {
    let mut s = Session::new();
    // A plate at z = 20 to 25 on two legs, 40 apart.
    from_rectangle(&mut s, [(0.0, 0.0), (60.0, 20.0)], "pad", 25.0, false);
    from_rectangle(&mut s, [(10.0, -5.0), (50.0, 25.0)], "pocket", 20.0, true);
    assert!(s.run("make_printing"));
    finding(&mut s, "Wide bridge");
    assert!(s.field_text("f_make_proposed").starts_with("Print it with"));
    let depth = s.cx.doc.undo_depth();
    s.press("f_make_do");
    assert_eq!(row_of(&s, "f_make_found", "Wide bridge"), None);
    assert_eq!(s.cx.doc.undo_depth(), depth, "only the check is turned");
    // And back again by the list.
    let up = row_of(&s, "f_make_ups", "+Z").expect("as it is drawn");
    choose(&mut s, "f_make_ups", up);
    assert!(row_of(&s, "f_make_found", "Wide bridge").is_some());
}

#[test]
fn the_walls_of_a_block_lean_after_a_click() {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (60.0, 40.0)], "pad", 3.0, false);
    assert!(s.run("make_moulding"));
    finding(&mut s, "No draft");
    s.press("f_make_do");
    assert_eq!(s.error, None);
    let draft = s.cx.doc.state.features.iter().find_map(|f| match &f.kind {
        FeatureKind::DraftAngle(d) => Some(d),
        _ => None,
    });
    let draft = draft.expect("a draft");
    assert_eq!(draft.faces.len(), 4);
    assert!(matches!(
        draft.neutral,
        Some(Reference::Sub(SubName::Face(_)))
    ));
    assert_eq!(row_of(&s, "f_make_found", "No draft"), None);
    assert!(volume(&s) < 60.0 * 40.0 * 3.0, "it leans inwards");
}

#[test]
fn a_body_without_sheet_metal_says_so() {
    let mut s = pocketed();
    assert!(s.run("make_sheet"));
    assert_eq!(s.error, None);
    assert!(s.field_text("f_make_note").contains("sheet metal tools"));
    assert!(s.list_rows("f_make_found").is_empty());
}

/// 100 x 60 x 40, work on every side: two clampings, and the window says what
/// holds each. Faces that stay free are picked and taken out by a second click.
#[test]
fn a_block_in_the_vice_lists_its_clampings() {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (100.0, 60.0)], "pad", 40.0, false);
    assert!(s.run("make_machining"));
    let shown = |s: &Session, key: &str| s.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(!shown(&s, "f_make_clampings") && !shown(&s, "f_make_hold_free"));
    let hold = |selected| FieldValue::Choice {
        options: &[],
        selected,
    };
    s.set_field("f_make_hold", hold(2));
    assert_eq!(s.error, None);
    assert_eq!(s.list_rows("f_make_clampings").len(), 2);
    assert!(s
        .field_text("f_make_facts")
        .contains("No fewer clampings do"));
    let bare = s.overlay().coloured.len();
    choose(&mut s, "f_make_clampings", 1);
    assert!(s.overlay().coloured.len() > bare, "the jaws are drawn");
    s.set_field("f_make_hold", hold(0));
    assert!(!shown(&s, "f_make_clampings"));
}

#[test]
fn the_thickness_of_a_part_is_shown_in_colours() {
    let mut s = pocketed();
    assert!(s.run("make_moulding"));
    s.set_field("f_make_thick_show", FieldValue::Bool(true));
    s.set_field("f_make_thick_least", FieldValue::Length(12.0));
    s.set_field("f_make_thick_most", FieldValue::Length(18.0));
    assert_eq!(s.error, None);
    // The floor of the pocket is 10 thick, its walls 15 and 20.
    let told = s.field_text("f_make_thick_told");
    assert!(told.starts_with("From 10"), "{told}");
    let overlay = s.overlay();
    let mut colours: Vec<[u8; 3]> = overlay.shaded.iter().map(|t| t.1[0]).collect();
    colours.sort_unstable();
    colours.dedup();
    assert_eq!(colours.len(), 3);
    assert_eq!(overlay.legend.unwrap().labels.len(), 4);
    s.set_field("f_make_thick_most", FieldValue::Length(5.0));
    let told = s.field_text("f_make_thick_told");
    assert!(told.contains("must not be more"), "{told}");
}
