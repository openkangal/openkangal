// SPDX-License-Identifier: AGPL-3.0-or-later
//! `Workspace::open_item`: every row of a product opened by its id, as a
//! double-click on it does (docs/design/mcp.md §4, `activate`).

use super::constraint_tests::{assembly, constrain_all};
use super::kinematics_tests::{p, slider_crank};
use crate::product::{constraint_item, is_context_item, root_item, view_id};

#[test]
fn a_constraint_opens_its_dialog() {
    let mut a = assembly();
    constrain_all(&mut a);
    a.ws.click_empty();
    let offset = a.ws.constraints(a.product)[4].id;
    assert_eq!(a.ws.open_item(constraint_item(offset)), Ok(()));
    assert_eq!(a.ws.active_id(), Some("asm_constraint_edit"));
    let rows = a.ws.dialog().expect("its dialog");
    assert!(rows.iter().any(|f| f.key == "f_asm_offset"));
    // Another one in its place, while the first is open.
    let contact = a.ws.constraints(a.product)[2].id;
    assert_eq!(a.ws.open_item(constraint_item(contact)), Ok(()));
    let rows = a.ws.dialog().expect("its dialog");
    assert!(!rows.iter().any(|f| f.key == "f_asm_offset"));
}

#[test]
fn a_component_opens_its_document_in_its_place() {
    let mut a = assembly();
    assert_eq!(a.ws.open_item(view_id(a.lever, 0)), Ok(()));
    assert_ne!(a.ws.active_document(), Some(a.product));
    assert!(a.ws.context_name().is_some(), "edited in the product");
    assert!(a.ws.leave_context());
    assert_eq!(a.ws.open_item(root_item()), Ok(()));
    assert_eq!(a.ws.active_document(), Some(a.product));
}

#[test]
fn mechanisms_and_joints_open_theirs_and_what_is_gone_is_refused() {
    let (mut ws, _) = slider_crank();
    let mechanism = &p(&ws).mechanisms[0];
    let (mechanism, joint) = (mechanism.id, mechanism.joints[0].id);
    assert_eq!(ws.open_item(constraint_item(mechanism)), Ok(()));
    assert_eq!(ws.active_id(), Some("kin_analysis"));
    assert_eq!(ws.open_item(constraint_item(joint)), Ok(()));
    assert_eq!(ws.active_id(), Some("kin_joint_edit"));
    let refused = ws.open_item(constraint_item(9999)).unwrap_err();
    assert_eq!(refused.key, "refuse_nothing_to_open");
    assert_eq!(ws.active_id(), None);
}

#[test]
fn a_double_click_in_the_view_opens_the_component_under_it() {
    let mut a = assembly();
    a.ws.open_shown(view_id(a.lever, 0));
    assert_ne!(a.ws.active_document(), Some(a.product));
    assert!(a.ws.in_context(), "edited in the product");
    let lever = a.ws.active_document();
    // One of the dimmed parts around it: that one in its place.
    let shown = a.ws.visible().solids;
    let mut shown = shown.iter().map(|s| s.feature);
    let around = shown.find(|f| is_context_item(*f));
    a.ws.open_shown(around.expect("the parts around it"));
    assert!(a.ws.in_context());
    assert_ne!(a.ws.active_document(), lever);
    assert_ne!(a.ws.active_document(), Some(a.product));
}

#[test]
fn a_double_click_in_the_view_is_a_pick_while_a_command_waits() {
    let mut a = assembly();
    a.ws.click_empty();
    assert!(a.ws.run("asm_offset"));
    a.ws.open_shown(view_id(a.lever, 0));
    assert_eq!(a.ws.active_document(), Some(a.product));
    assert_eq!(a.ws.active_id(), Some("asm_offset"));
    // With none, what opens nothing says so.
    a.ws.cancel();
    a.ws.open_shown(constraint_item(9999));
    assert!(a.ws.status_text.is_some());
}
