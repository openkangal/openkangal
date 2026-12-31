// SPDX-License-Identifier: AGPL-3.0-or-later
//! What counts of a component (docs/design/component-state.md): the
//! switches in the view, the lists, the mass and a drawing; another holder;
//! a new part on a face.

use super::asm_values_and_numbering_tests::{fix, jaw, product, update};
use super::constraint_tests::{bracket, face, pick, plane};
use crate::command::FieldValue;
use crate::product::{root_item, view_id, ComponentId};
use crate::session::Session;
use crate::workspace::Workspace;
use glam::DVec3;

const YES: FieldValue = FieldValue::Bool(true);

/// A bracket, two jaws and a jig of the same shape as a jaw.
fn clamp() -> (Workspace, Vec<ComponentId>) {
    let parts: &[(&str, fn(&mut Session))] = &[("Bracket", bracket), ("Jaw", jaw), ("Jig", jaw)];
    let (ws, _, ids) = product(parts, &["Bracket", "Jaw", "Jaw", "Jig"]);
    (ws, ids)
}

/// Component State on `components` with `rows` set.
fn state(ws: &mut Workspace, components: &[ComponentId], rows: &[(&str, FieldValue)]) {
    ws.click_empty();
    assert!(ws.run("asm_component_state"));
    for c in components {
        ws.click(view_id(*c, 0), false);
    }
    for (key, value) in rows {
        ws.set_field(key, value.clone());
    }
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
}

fn listed(ws: &mut Workspace) -> (Vec<String>, String) {
    ws.click_empty();
    assert!(ws.run("asm_bill"));
    ws.sync_products();
    let rows = ws.list_rows("f_bom_rows");
    let texts = rows.iter().map(|r| ws.list_row_text(r)).collect();
    let mass = ws.field_text("f_bom_mass");
    ws.cancel();
    (texts, mass)
}

fn typed(kg: f64) -> [(&'static str, FieldValue); 2] {
    [
        ("f_asm_state_typed", YES),
        ("f_asm_state_mass", FieldValue::Number(kg)),
    ]
}

#[test]
fn a_component_that_is_off_is_nowhere() {
    let (mut ws, ids) = clamp();
    fix(&mut ws, ids[3]);
    state(&mut ws, &ids[..1], &typed(5.2));
    state(&mut ws, &ids[1..3], &typed(3.0));
    state(&mut ws, &ids[3..], &typed(10.0));
    let (rows, mass) = listed(&mut ws);
    assert_eq!(rows, ["1 x Bracket", "2 x Jaw", "1 x Jig"]);
    assert_eq!(mass, "21.200 kg");

    // The jig is drawn, not listed and weighs nothing.
    let shown = ws.cx.build.shapes.len();
    let jig = [
        ("f_asm_state_not_listed", YES),
        ("f_asm_state_weightless", YES),
    ];
    state(&mut ws, &ids[3..], &jig);
    assert_eq!(ws.cx.build.shapes.len(), shown);
    let (rows, mass) = listed(&mut ws);
    assert_eq!(rows, ["1 x Bracket", "2 x Jaw"]);
    assert_eq!(mass, "11.200 kg");

    // Off: gone from the view too, its Fix rests; undo brings it back.
    let depth = ws.cx.doc.undo_depth();
    state(&mut ws, &ids[2..], &[("f_asm_state_off", YES)]);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    assert_eq!(ws.cx.build.shapes.len(), shown - 2);
    let (rows, mass) = listed(&mut ws);
    assert_eq!(rows, ["1 x Bracket", "1 x Jaw"]);
    assert_eq!(mass, "8.200 kg");
    let p = ws.cx.doc.product().unwrap();
    assert!(p.rests(&p.constraints[0]));
    update(&mut ws);
    assert!(ws.run("undo"));
    ws.sync_products();
    assert_eq!(ws.cx.build.shapes.len(), shown);
}

/// Measure Inertia weighs what was typed, too.
#[test]
fn a_typed_mass_is_what_the_product_weighs() {
    let (mut ws, ids) = clamp();
    state(&mut ws, &ids[..1], &typed(5.2));
    state(&mut ws, &ids[1..3], &typed(3.0));
    state(&mut ws, &ids[3..], &[("f_asm_state_weightless", YES)]);
    let build = &ws.cx.build;
    let weights = &ws.cx.constraints.weights;
    let all = kangal_commands::mass::of_product(build, weights, None, |_| true);
    assert!((all.sum.mass - 11.2).abs() < 1e-9, "{}", all.sum.mass);
    assert!(!all.default_density);
}

#[test]
fn numbers_stay_with_their_parts() {
    let (mut ws, ids) = clamp();
    let number = |ws: &mut Workspace| {
        ws.click_empty();
        assert!(ws.run("asm_generate_numbering"));
        let first = FieldValue::Integer {
            value: 101,
            min: 1,
            max: 1_000_000,
        };
        ws.set_field("f_asm_numbering_first", first);
        ws.set_field_text("f_asm_numbering_prefix", "P-");
        ws.ok();
        assert!(ws.error.is_none(), "{:?}", ws.error);
        ws.sync_products();
    };
    number(&mut ws);
    assert_eq!(
        listed(&mut ws).0,
        ["[P-101] 1 x Bracket", "[P-102] 2 x Jaw", "[P-103] 1 x Jig"]
    );
    ws.click(view_id(ids[0], 0), false);
    assert!(ws.run("delete"));
    ws.sync_products();
    ws.click(root_item(), false);
    assert!(ws.run("asm_new_part"));
    ws.sync_products();
    number(&mut ws);
    let rows = listed(&mut ws).0;
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(rows[2].starts_with("[P-104] 1 x "), "{rows:?}");
}

#[test]
fn a_bolt_goes_into_a_kit_and_stays_in_place() {
    let (mut ws, ids) = clamp();
    let p = ws.cx.doc.product_mut().unwrap();
    let kit = p.insert_component(None, "Kit".into()).unwrap();
    let shift = kangal_kernel::transform::Transform::translation(DVec3::new(100.0, 0.0, 0.0));
    p.set_world(kit, &shift);
    ws.sync_products();
    let place = |ws: &Workspace| ws.cx.doc.product().unwrap().world(ids[1]).unwrap();
    let before = place(&ws);
    ws.click_empty();
    assert!(ws.run("asm_move_into"));
    ws.click(view_id(ids[1], 0), false);
    let next = FieldValue::Slot {
        filled: None,
        active: true,
    };
    ws.set_field("f_asm_move_into", next);
    ws.click(view_id(kit, 0), false);
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let p = ws.cx.doc.product().unwrap();
    assert_eq!(p.parent_of(ids[1]), Some(kit));
    assert!((place(&ws).translation - before.translation).length() < 1e-9);

    // The kit is lifted: its jaw counts beside the other one.
    state(&mut ws, &[kit], &[("f_asm_state_lifted", YES)]);
    let rows = listed(&mut ws).0;
    assert_eq!(rows, ["1 x Bracket", "2 x Jaw", "1 x Jig"]);
}

#[test]
fn a_new_part_begins_on_the_face_clicked() {
    let (mut ws, ids) = clamp();
    let p = ws.active_document().unwrap();
    let many = ws.components(p).len();
    ws.click_empty();
    assert!(ws.run("asm_new_part_at"));
    // Under the jaw: z goes down, out of the material.
    let under = face(&ws, ids[1], plane(-DVec3::Z, 0.0));
    pick(&mut ws, under);
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    let all = ws.components(p);
    assert_eq!(all.len(), many + 1);
    let product = ws.cx.doc.product().unwrap();
    let at = product.world(all[many].id).unwrap();
    assert!((at.vector(DVec3::Z) + DVec3::Z).length() < 1e-9);
    assert!((at.vector(DVec3::X) - DVec3::X).length() < 1e-9, "the 40");
    assert!(at.translation.z.abs() < 1e-9);
}
