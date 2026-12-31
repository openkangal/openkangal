// SPDX-License-Identifier: AGPL-3.0-or-later
//! A selection box that is sent empty lets go of all it held, active or not:
//! that is what a click on the active box and a new list of names send. The
//! faces of before used to stay beside the new ones.

use crate::analysis::item;
use crate::bars::{analysis_of, clamp, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec3;

const EMPTY: FieldValue = FieldValue::Slot {
    filled: None,
    active: true,
};

fn edit(ws: &mut Workspace, id: crate::analysis::ItemId) {
    ws.click_empty();
    ws.click(item(id), false);
    assert!(ws.run("ana_edit"));
}

#[test]
fn a_support_takes_only_the_new_faces() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    let held = |ws: &Workspace| {
        let a = ws.cx.doc.analysis().unwrap();
        a.studies[0].restraints[0].clone()
    };
    let before = held(&ws);
    edit(&mut ws, before.id);
    ws.set_field("f_ana_faces", EMPTY);
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    ws.ok();
    accepted(&ws);
    let after = held(&ws);
    assert_eq!(after.supports.len(), 1);
    assert_ne!(after.supports, before.supports);
}

#[test]
fn a_side_of_a_connection_is_emptied() {
    let mut ws = analysis_of(Made::TwoBodies);
    let id = ws.cx.doc.analysis().unwrap().connections[0].id;
    edit(&mut ws, id);
    ws.set_field("f_ana_side_first", EMPTY);
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_two_sides"));
}

#[test]
fn a_face_group_takes_only_the_new_faces() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.run("ana_face_group"));
    click_at(&mut ws, DVec3::new(0.0, 10.0, 5.0), -DVec3::X);
    ws.set_field("f_ana_faces", EMPTY);
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.groups[0].faces().count(), 1);
}

/// A search with a larger gap finds the same place: nothing is added beside it.
#[test]
fn a_wider_search_adds_no_second_connection() {
    let mut ws = analysis_of(Made::TwoBodies);
    let of = |ws: &Workspace| ws.cx.doc.analysis().unwrap().connections.clone();
    let before = of(&ws);
    assert_eq!(before.len(), 1);
    assert!(ws.run("ana_find"));
    ws.set_field("f_ana_find_tolerance", FieldValue::Length(1.0));
    ws.ok();
    accepted(&ws);
    let after = of(&ws);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id, before[0].id);
}
