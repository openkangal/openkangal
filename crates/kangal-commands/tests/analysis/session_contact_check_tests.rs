// SPDX-License-Identifier: AGPL-3.0-or-later
//! Check Contacts (docs/design/analysis-bodies.md, "Check Contacts") in the
//! window, on a bar of two bodies that touch at one face of 20 by 10.

use crate::analysis::Behaviour;
use crate::bars::{analysis_of, Made};
use crate::bolt_tension_tests::edit;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::workspace::Workspace;

#[test]
fn it_shows_how_the_faces_lie_without_computing() {
    let mut ws = analysis_of(Made::TwoBodies);
    assert!(ws.run("ana_contact_check"));
    assert_eq!(ws.error, None);
    // No mesh is made unasked.
    assert!(ws.cx.analysis.body_meshes.is_empty());
    assert!(ws.list_rows("f_ana_pairs").is_empty());
    ws.press("f_ana_pairs_look");
    assert_eq!(ws.error, None);
    assert_eq!(ws.cx.analysis.body_meshes.len(), 2);
    assert_eq!(ws.list_rows("f_ana_pairs").len(), 1);
    // Found connections are bonded; both faces lie whole on each other.
    let area = ws.field_text("f_ana_pair_area");
    assert!(area.contains("(100 %, 100 %)"), "{area}");
    ws.ok();
    let a = ws.cx.doc.analysis().unwrap();
    assert!(a.studies.iter().all(|s| s.solution.is_none()));
}

#[test]
fn a_single_part_has_no_pairs_to_look_at() {
    let mut ws = analysis_of(Made::OneBody);
    // Refused before it opens: that is a notice, not an error of a dialog.
    ws.run("ana_contact_check");
    assert_eq!(ws.notice, Some("err_ana_one_body"));
    assert_eq!(ws.active_id(), None);
}

#[test]
fn the_limit_of_friction_is_kept_with_the_connection() {
    let mut ws = analysis_of(Made::TwoBodies);
    edit(&mut ws, |_| true);
    let friction = FieldValue::Choice {
        options: Behaviour::KEYS,
        selected: 3,
    };
    ws.set_field("f_ana_behaviour", friction);
    ws.set_field("f_ana_friction_most", FieldValue::Number(140.0));
    ws.ok();
    assert_eq!(ws.error, None);
    let c = &ws.cx.doc.analysis().unwrap().connections[0];
    assert_eq!(c.most_friction, Some(140.0));
}

/// Wear and a pressure that enters are asked for where a study follows the way of
/// the loads, and kept with the connection.
#[test]
fn wear_is_shown_with_a_nonlinear_study() {
    let mut ws = analysis_of(Made::TwoBodies);
    let open = |ws: &mut Workspace| {
        edit(ws, |_| true);
        let friction = FieldValue::Choice {
            options: Behaviour::KEYS,
            selected: 3,
        };
        ws.set_field("f_ana_behaviour", friction);
    };
    let shown = |ws: &Workspace, key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    open(&mut ws);
    assert!(!shown(&ws, "f_ana_wear_first"));
    ws.cancel();
    assert!(begin_study(&mut ws, "ana_case_nonlinear"));
    ws.ok();
    open(&mut ws);
    assert!(shown(&ws, "f_ana_wear_first") && !shown(&ws, "f_ana_wear_repeats"));
    ws.set_field("f_ana_wear_first", FieldValue::Number(10.0));
    ws.set_field("f_ana_wear_repeats", FieldValue::Number(0.0));
    ws.set_field("f_ana_pressure_enters", FieldValue::Bool(true));
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_wear_repeats"));
    ws.set_field("f_ana_wear_repeats", FieldValue::Number(2e4));
    ws.ok();
    assert_eq!(ws.error, None);
    let c = &ws.cx.doc.analysis().unwrap().connections[0];
    let wear = c.wear.unwrap();
    assert_eq!((wear.sides, wear.repeats), ([10.0, 0.0], 2e4));
    assert_eq!(c.enters, Some(1.0));
}
