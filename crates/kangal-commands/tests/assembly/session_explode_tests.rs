// SPDX-License-Identifier: AGPL-3.0-or-later
//! Explode (`asm_explode`, docs/design/assembly.md "Explode"): the preview
//! moves the placements while the dialog is open, OK keeps them as one
//! undo step, Cancel puts every component back, a fixed one stays.

use crate::command::FieldValue;
use crate::common::products::{block, product_of};
use crate::product::{root_item, view_id, ComponentId};
use crate::workspace::Workspace;
use glam::DVec3;

/// Two 20 x 20 x 10 blocks at x = 0 and x = 60: their box centres are 60
/// apart, 30 on each side of the centre at x = 40.
fn two_blocks() -> (Workspace, Vec<ComponentId>) {
    product_of(
        &[("Left", block), ("Right", block)],
        &["/work/parts/Left.kpart", "/work/parts/Right.kpart"],
        &[DVec3::ZERO, DVec3::new(60.0, 0.0, 0.0)],
    )
}

fn x_of(ws: &Workspace, c: ComponentId) -> f64 {
    ws.cx.doc.product().unwrap().world(c).unwrap().translation.x
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-9, "{got} != {want}");
}

#[test]
fn explode_spreads_the_blocks_live_and_cancel_puts_them_back() {
    let (mut ws, ids) = two_blocks();
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("asm_explode"));
    assert_eq!(ws.active_id(), Some("asm_explode"));
    // The product itself, with nothing selected: no error.
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let selection = ws.dialog().unwrap();
    assert!(selection.iter().any(|f| f.key == "f_explode_selection"
        && matches!(f.value, FieldValue::Slot { filled: Some(crate::command::Pick::Feature(r)), .. } if r == root_item())));
    // Factor 1: each block goes 30 further out.
    near(x_of(&ws, ids[0]), -30.0);
    near(x_of(&ws, ids[1]), 90.0);
    ws.set_field("f_explode_factor", FieldValue::Number(0.5));
    near(x_of(&ws, ids[0]), -15.0);
    near(x_of(&ws, ids[1]), 75.0);
    ws.cancel();
    near(x_of(&ws, ids[0]), 0.0);
    near(x_of(&ws, ids[1]), 60.0);
    assert_eq!(ws.cx.doc.undo_depth(), depth, "Cancel leaves no step");
}

#[test]
fn explode_ok_is_one_undo_step_and_a_fixed_block_stays() {
    let (mut ws, ids) = two_blocks();
    ws.click(view_id(ids[0], 0), false);
    assert!(ws.run("asm_fix"));
    ws.click_empty();
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("asm_explode"));
    ws.ok();
    assert!(ws.active_id().is_none());
    near(x_of(&ws, ids[0]), 0.0);
    near(x_of(&ws, ids[1]), 90.0);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1, "one step");
    assert!(ws.run("undo"));
    near(x_of(&ws, ids[1]), 60.0);
}

#[test]
fn explode_with_nothing_to_spread_leaves_no_undo_step() {
    let (mut ws, _) = two_blocks();
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("asm_explode"));
    ws.set_field("f_explode_factor", FieldValue::Number(0.0));
    ws.ok();
    assert_eq!(ws.cx.doc.undo_depth(), depth);
}
