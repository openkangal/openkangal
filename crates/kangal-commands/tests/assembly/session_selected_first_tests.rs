// SPDX-License-Identifier: AGPL-3.0-or-later
//! Components selected before a command that takes a list of them
//! (`Command::reads_selection`): each stands in the list once.

use super::equal_gaps_tests::{gap, rack};
use crate::command::FieldValue;
use crate::product::{view_id, ComponentId};
use crate::workspace::Workspace;

fn select(ws: &mut Workspace, components: &[ComponentId]) {
    ws.click_empty();
    for c in components {
        ws.click(view_id(*c, 0), true);
    }
    assert_eq!(ws.cx.selection.len(), components.len());
}

fn accept(ws: &mut Workspace) {
    ws.ok();
    assert_eq!(ws.error, None);
    ws.sync_products();
}

#[test]
fn boards_selected_before_get_equal_gaps() {
    let (mut ws, ids) = rack();
    select(&mut ws, &ids);
    assert!(ws.run("asm_equal_gaps"));
    assert!((gap(&ws).unwrap() - 20.0).abs() < 1e-9);
    // One more click takes a board out, as ever: (160 - 10 - 20 - 40) / 2.
    ws.click(view_id(ids[2], 0), false);
    assert!((gap(&ws).unwrap() - 45.0).abs() < 1e-9);
}

#[test]
fn components_selected_before_are_switched_off() {
    let (mut ws, ids) = rack();
    select(&mut ws, &ids[1..3]);
    assert!(ws.run("asm_component_state"));
    ws.set_field("f_asm_state_off", FieldValue::Bool(true));
    accept(&mut ws);
    let p = ws.cx.doc.product().unwrap();
    let off = ids.iter().map(|c| p.component(*c).unwrap().off);
    assert_eq!(off.collect::<Vec<_>>(), [false, true, true, false]);
}

#[test]
fn a_board_selected_before_goes_into_the_product_clicked() {
    let (mut ws, ids) = rack();
    let p = ws.cx.doc.product_mut().unwrap();
    let kit = p.insert_component(None, "Kit".into()).unwrap();
    ws.sync_products();
    select(&mut ws, &ids[1..2]);
    assert!(ws.run("asm_move_into"));
    ws.click(view_id(kit, 0), false);
    accept(&mut ws);
    let p = ws.cx.doc.product().unwrap();
    assert_eq!(p.parent_of(ids[1]), Some(kit));
}
