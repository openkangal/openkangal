// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is held twice (docs/design/assembly.md "Held twice"): named by
//! Analyze Constraints and Mechanism Analysis, as information.

use super::asm_values_and_numbering_tests::{fix, jaw, product, update};
use super::constraint_tests::{constrain, face, plane};
use super::kinematics_tests::{bar, hinge, product as placed, row, slider_crank};
use crate::command::{FieldValue, SelItem};
use crate::product::{constraint_item, view_id};
use crate::session::Session;
use crate::workspace::Workspace;
use glam::DVec3;

fn select(ws: &mut Workspace, key: &'static str) {
    let selected = Some(0);
    ws.set_field(key, FieldValue::List { rows: 1, selected });
}

#[test]
fn of_two_equal_offsets_one_is_named() {
    let (mut ws, _, ids) = product(&[("Jaw", jaw as fn(&mut Session))], &["Jaw", "Jaw"]);
    fix(&mut ws, ids[0]);
    for _ in 0..2 {
        let back = face(&ws, ids[1], plane(-DVec3::Y, 0.0));
        let front = face(&ws, ids[0], plane(DVec3::Y, 20.0));
        let apart = [("f_asm_offset", FieldValue::Length(15.0))];
        // Before the first update both parts stand at the same place.
        constrain(&mut ws, "asm_offset", back, front, &apart);
    }
    update(&mut ws);
    ws.click_empty();
    assert!(ws.run("asm_analyze_constraints"));
    let rows = ws.list_rows("f_ac_spare");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].key, "asm_ac_spare");
    assert_eq!(rows[0].text.as_deref(), Some("Offset.1"));
    assert!(row(&ws, "f_ac_partly").is_none());
    assert_eq!(
        row(&ws, "f_ac_result"),
        Some(FieldValue::Info("asm_ac_all_hold")),
        "no fault"
    );
    select(&mut ws, "f_ac_spare");
    let k = ws.cx.doc.product().unwrap().constraints.last().unwrap();
    assert_eq!(k.name, "Offset.2");
    let newest = SelItem::Feature(constraint_item(k.id));
    assert_eq!(ws.cx.selection, [newest]);
    ws.ok();
}

#[test]
fn the_second_hinge_of_a_door_is_named_and_a_linkage_is_harmless() {
    let parts = vec![
        (
            "Frame",
            DVec3::ZERO,
            bar(-50.0, 50.0, 20.0, vec![(0.0, 5.0)]),
        ),
        (
            "Door",
            DVec3::new(0.0, 0.0, 5.0),
            bar(-10.0, 90.0, 10.0, vec![(0.0, 5.0)]),
        ),
    ];
    let (mut ws, c) = placed(parts);
    for _ in 0..2 {
        hinge(&mut ws, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[]);
    }
    ws.click_empty();
    assert!(ws.run("kin_analysis"));
    let rows = ws.list_rows("f_kin_spare");
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].text.as_deref(),
        Some("Revolute.2: holds the same as Revolute.1")
    );
    assert!(row(&ws, "f_kin_partly").is_none());
    ws.ok();

    let (mut ws, _) = slider_crank();
    ws.click_empty();
    assert!(ws.run("kin_analysis"));
    assert!(row(&ws, "f_kin_spare").is_none());
    let said = ws.field_text("f_kin_partly");
    assert!(said.starts_with("Revolute.1, Revolute.2, Revolute.3, Prismatic.1"));
    assert!(said.contains("harmless"), "{said}");
    assert_eq!(row(&ws, "f_kin_ready"), Some(FieldValue::Info("yes")));
    ws.ok();
}

/// Fix Together is written with more equations than it holds directions; by
/// itself it holds nothing twice.
#[test]
fn a_fix_together_alone_is_not_held_twice() {
    let (mut ws, _, ids) = product(&[("Jaw", jaw as fn(&mut Session))], &["Jaw", "Jaw"]);
    fix(&mut ws, ids[0]);
    ws.click_empty();
    ws.click(view_id(ids[0], 0), false);
    ws.click(view_id(ids[1], 0), true);
    assert!(ws.run("asm_fix_together"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    ws.click_empty();
    assert!(ws.run("asm_analyze_constraints"));
    assert!(row(&ws, "f_ac_spare").is_none());
    assert!(row(&ws, "f_ac_partly").is_none());
    ws.ok();
}
