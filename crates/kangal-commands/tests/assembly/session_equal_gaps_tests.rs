// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equal Gaps (`asm_equal_gaps`, docs/design/assembly.md, "Equal Gaps"):
//! boards of different thickness in a rack.

use crate::command::FieldValue;
use crate::common::products::{pad, product_of, rectangle};
use crate::product::{view_id, ComponentId};
use crate::session::Session;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// A board `x` thick, 40 wide and 5 high.
fn board(s: &mut Session, x: f64) {
    pad(s, false, rectangle(DVec2::ZERO, DVec2::new(x, 40.0)), 5.0);
}

/// Boards 10, 20, 30 and 40 thick, the outer ones from 0 to 160.
pub(super) fn rack() -> (Workspace, Vec<ComponentId>) {
    product_of(
        &[
            ("A", |s| board(s, 10.0)),
            ("B", |s| board(s, 20.0)),
            ("C", |s| board(s, 30.0)),
            ("D", |s| board(s, 40.0)),
        ],
        &["A", "B", "C", "D"]
            .map(|n| ["/work/parts/", n, ".kpart"].concat())
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        &[
            DVec3::ZERO,
            DVec3::new(15.0, 7.0, 0.0),
            DVec3::new(50.0, 0.0, 3.0),
            DVec3::new(120.0, 0.0, 0.0),
        ],
    )
}

fn at(ws: &Workspace, c: ComponentId) -> DVec3 {
    ws.cx.doc.product().unwrap().world(c).unwrap().translation
}

pub(super) fn gap(ws: &Workspace) -> Option<f64> {
    let fields = ws.dialog().unwrap();
    let row = fields.iter().find(|f| f.key == "f_asm_gap_gap")?;
    match row.value {
        FieldValue::Reading { value, .. } => Some(value),
        _ => None,
    }
}

#[test]
fn blocks_of_different_size_get_equal_gaps() {
    let (mut ws, ids) = rack();
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("asm_equal_gaps"));
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_gap_three"));
    ws.error = None;
    // In any order.
    for i in [2, 0, 3, 1] {
        ws.click(view_id(ids[i], 0), false);
    }
    assert!((gap(&ws).unwrap() - 20.0).abs() < 1e-9);
    // Nothing moves before OK.
    assert!((at(&ws, ids[1]).x - 15.0).abs() < 1e-9);
    ws.ok();
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let places = [
        (0.0, 0.0, 0.0),
        (30.0, 7.0, 0.0),
        (70.0, 0.0, 3.0),
        (120.0, 0.0, 0.0),
    ];
    for (c, want) in ids.iter().zip(places) {
        assert!((at(&ws, *c) - DVec3::from(want)).length() < 1e-9);
    }
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1, "one step");
    // Equal already: no step.
    ws.click_empty();
    assert!(ws.run("asm_equal_gaps"));
    for c in &ids {
        ws.click(view_id(*c, 0), false);
    }
    ws.ok();
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    assert!(ws.run("undo"));
    assert!((at(&ws, ids[1]).x - 15.0).abs() < 1e-9);
}

#[test]
fn a_fixed_board_between_is_named_and_nothing_moves() {
    let (mut ws, ids) = rack();
    // One at the end may be fixed, for it stays anyway.
    for c in [ids[0], ids[2]] {
        ws.click_empty();
        ws.click(view_id(c, 0), false);
        assert!(ws.run("asm_fix"));
    }
    ws.click_empty();
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("asm_equal_gaps"));
    for c in &ids {
        ws.click(view_id(*c, 0), false);
    }
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_gap_held"));
    assert_eq!(ws.cx.doc.undo_depth(), depth);
    assert!((at(&ws, ids[1]).x - 15.0).abs() < 1e-9);
    // Taken out, the others share the room: (160 - 10 - 20 - 40) / 2.
    ws.error = None;
    ws.click(view_id(ids[2], 0), false);
    assert!((gap(&ws).unwrap() - 45.0).abs() < 1e-9);
    ws.ok();
    assert!((at(&ws, ids[1]).x - 55.0).abs() < 1e-9);
}
