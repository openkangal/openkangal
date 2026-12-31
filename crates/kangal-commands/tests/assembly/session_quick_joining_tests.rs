// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joining quickly (docs/design/quick-joining.md): the middle between two
//! faces, copies with their constraints, and a linkage under the hand.

use super::constraint_tests::{
    assembly, bounds, constrain, constrain_all, cylinder, face, pick, plane, state,
};
use crate::asm_constraint::ConstraintKind;
use crate::command::FieldValue;
use crate::common::products::move_to;
use crate::product::view_id;
use glam::DVec3;

/// The lever (10 wide) in the middle of the plate (0 to 40): its side stands
/// at 15 and its own middle at 20.
#[test]
fn a_block_stays_in_the_middle_of_a_plate() {
    let mut a = assembly();
    let ws = &mut a.ws;
    ws.click(view_id(a.bracket, 0), false);
    assert!(ws.run("asm_fix"));
    ws.click_empty();
    assert!(ws.run("asm_middle"));
    let at = face(ws, a.lever, plane(DVec3::NEG_Y, 0.0));
    pick(ws, at);
    let at = face(ws, a.bracket, plane(DVec3::NEG_Y, 0.0));
    pick(ws, at);
    let at = face(ws, a.bracket, plane(DVec3::Y, 40.0));
    pick(ws, at);
    ws.set_field(
        "f_asm_first_face",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    let at = face(ws, a.lever, plane(DVec3::Y, 10.0));
    pick(ws, at);
    ws.ok();
    assert_eq!(ws.error, None);
    let k = ws.cx.doc.product().unwrap().constraints.last().unwrap();
    assert!(matches!(k.kind, ConstraintKind::Middle { .. }));
    assert_eq!(k.elements.len(), 4);
    assert!(ws.run("asm_update"));
    ws.sync_products();
    let (lo, hi) = bounds(ws, a.lever);
    assert!(
        (lo.y - 15.0).abs() < 1e-6 && (hi.y - 25.0).abs() < 1e-6,
        "{lo} {hi}"
    );
    assert_eq!(state(ws, a.product, "Middle.1"), "satisfied");
}

/// The first bolt with its axis in one hole, copied into the other.
#[test]
fn a_bolt_is_copied_with_its_constraints() {
    let mut a = assembly();
    constrain_all(&mut a);
    let ws = &mut a.ws;
    assert!(ws.run("asm_update"));
    ws.sync_products();
    let before = ws.cx.doc.product().unwrap().clone();
    let bolt = a.bolts[0];
    let on_bolt = |k: &&crate::asm_constraint::Constraint| k.components().contains(&bolt);
    let own = before.constraints.iter().filter(on_bolt).count();
    ws.click_empty();
    ws.click(view_id(bolt, 0), false);
    assert!(ws.run("asm_copy_constraints"));
    let undo = ws.cx.doc.undo_depth();
    // The hole of the bolt is asked first or second; the plate stays.
    let rows = ws.dialog().unwrap();
    let list = rows
        .iter()
        .find(|f| f.key == "f_asm_copy_partners")
        .unwrap();
    let FieldValue::List { rows, .. } = list.value else {
        panic!("a list")
    };
    assert_eq!(rows, 2);
    let hole = face(ws, a.bracket, cylinder(4.0, 20.0, 30.0));
    for row in 0..rows {
        let selected = Some(row);
        ws.set_field("f_asm_copy_partners", FieldValue::List { rows, selected });
        ws.click_sub(hole.0, hole.1, false);
        // A flat face does not give way to a hole.
        ws.error = None;
    }
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.cx.doc.undo_depth(), undo + 1);
    ws.sync_products();
    let p = ws.cx.doc.product().unwrap().clone();
    assert_eq!(p.constraints.len(), before.constraints.len() + own);
    let new = p.all().iter().map(|c| c.id).max().unwrap();
    let (lo, hi) = bounds(ws, new);
    let middle = (lo + hi) / 2.0;
    assert!(
        (middle.x - 20.0).abs() < 1e-5 && (middle.y - 30.0).abs() < 1e-5,
        "{middle}"
    );
    let (was, _) = bounds(ws, bolt);
    assert!((lo.z - was.z).abs() < 1e-5, "at the height of the first");
}

/// The lever stands beside the bracket, where the hand can take it, and the
/// shaft's shoulder lies in the plane of its top: pulled in Manipulation, the shaft comes
/// along; without the row it stays behind.
#[test]
fn what_is_tied_to_a_component_moves_along() {
    for along in [true, false] {
        let mut a = assembly();
        let ws = &mut a.ws;
        move_to(ws, a.lever, DVec3::new(0.0, -60.0, 0.0));
        ws.sync_products();
        let top = face(ws, a.lever, plane(DVec3::Z, 5.0));
        let end = face(ws, a.shaft, plane(DVec3::Z, 5.0));
        constrain(ws, "asm_coincidence", top, end, &[]);
        assert!(ws.run("asm_update"));
        ws.sync_products();
        let at = |ws: &crate::workspace::Workspace, c| {
            ws.cx.doc.product().unwrap().world(c).unwrap().translation
        };
        let (lever, shaft) = (at(ws, a.lever), at(ws, a.shaft));
        ws.click_empty();
        assert!(ws.run("asm_manipulation"));
        ws.set_field(
            "f_manip_mode",
            FieldValue::Choice {
                options: &[],
                selected: 2,
            },
        );
        ws.set_field("f_with_constraints", FieldValue::Bool(false));
        ws.set_field("f_manip_linkage", FieldValue::Bool(along));
        // Along z, seen from the side: the lever at its far end.
        let (lo, hi) = bounds(ws, a.lever);
        let z = (lo.z + hi.z) / 2.0;
        let ray = |z: f64| kangal_kernel::geom::Ray {
            origin: DVec3::new(hi.x + 200.0, (lo.y + hi.y) / 2.0, z),
            dir: DVec3::NEG_X,
        };
        assert!(ws.move_start(crate::session_move::Grab::Model, &ray(z)));
        ws.move_drag(&ray(z + 12.0));
        ws.move_end();
        let up = at(ws, a.lever).z - lever.z;
        assert!((up - 12.0).abs() < 1e-5, "{up}");
        let came = at(ws, a.shaft).z - shaft.z;
        let want = if along { 12.0 } else { 0.0 };
        assert!((came - want).abs() < 1e-5, "{along}: {came}");
    }
}
