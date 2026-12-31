// SPDX-License-Identifier: AGPL-3.0-or-later
//! Components that are not loaded (docs/design/large-products.md): a box, a
//! row and a mass; their files are not opened until they are asked for.

use super::asm_tools_tests::product;
use super::constraint_tests::bracket;
use crate::command::FieldValue;
use crate::common::products::{bolt, bounds, shaft, Disk};
use crate::product::{view_id, ComponentId};
use crate::session::Session;
use crate::workspace::assembly::Status;
use crate::workspace::Workspace;
use glam::DVec3;

const PRODUCT: &str = "/work/parts/Frame.kproduct";

/// A bracket, two bolts and a shaft, saved.
fn frame() -> (Workspace, Disk, u32, Vec<ComponentId>) {
    let parts: &[(&str, fn(&mut Session))] =
        &[("Bracket", bracket), ("Bolt", bolt), ("Shaft", shaft)];
    let (mut ws, mut disk, p, ids) = product(parts, &["Bracket", "Bolt", "Bolt", "Shaft"]);
    disk.save_as.push(PRODUCT.into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    assert!(ws.close_document(p, true).is_ok());
    // Opened again, so that the parts are there for the product alone.
    let mut ws = Workspace::empty();
    assert!(ws.opened(&disk.files[PRODUCT].clone(), Some(PRODUCT.into())));
    disk.serve(&mut ws);
    let p = ws.active_document().unwrap();
    (ws, disk, p, ids)
}

/// Loaded Components with choice `how` on `components`.
fn loading(ws: &mut Workspace, how: usize, components: &[ComponentId]) {
    ws.click_empty();
    assert!(ws.run("asm_loading"));
    let options: &[&str] = &[];
    let choice = FieldValue::Choice {
        options,
        selected: how,
    };
    ws.set_field("f_asm_loading_how", choice);
    for c in components {
        ws.click(view_id(*c, 0), false);
    }
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    assert!(ws.error.is_none(), "{:?}", ws.error);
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

#[test]
fn what_is_not_loaded_is_a_box_a_row_and_a_mass() {
    let (mut ws, mut disk, p, ids) = frame();
    let before = listed(&mut ws);
    let (shown, open) = (ws.visible().solids.len(), ws.documents().len());
    // One of two bolts: its document stays, for the other one.
    loading(&mut ws, 0, &ids[1..2]);
    assert_eq!(ws.components(p)[1].status, Status::Unloaded);
    assert_eq!(ws.documents().len(), open);
    assert_eq!(ws.visible().solids.len(), shown - 1);
    loading(&mut ws, 0, &ids[2..3]);
    assert_eq!(ws.documents().len(), open - 1);
    assert_eq!(ws.visible().solids.len(), shown - 2);
    assert_eq!(ws.assembly.boxes.len(), 2);
    assert_eq!(listed(&mut ws), before);
    assert_eq!(ws.not_loaded_text(), None, "nothing is wrong");
    let absent = &ws.cx.constraints.absent;
    assert_eq!(absent.len(), 2);

    // Stored so, and opened so.
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    let text = disk.files[PRODUCT].clone();
    let mut ws = Workspace::empty();
    assert!(ws.opened(&text, Some(PRODUCT.into())));
    disk.serve(&mut ws);
    let p = ws.active_document().unwrap();
    assert_eq!(ws.documents().len(), open - 1);
    assert_eq!(ws.components(p)[2].status, Status::Unloaded);
    assert_eq!(listed(&mut ws), before);
    let boxes = ws.assembly.boxes.clone();

    // All again: the box held what is there now.
    loading(&mut ws, 2, &[]);
    disk.serve(&mut ws);
    ws.sync_products();
    assert_eq!(ws.components(p)[1].status, Status::Loaded);
    assert_eq!(ws.visible().solids.len(), shown);
    assert!(ws.assembly.boxes.is_empty());
    assert_eq!(listed(&mut ws), before);
    let bolt = &ws.assembly.shapes[1..2];
    let (lo, hi) = bounds(bolt);
    let within = |c: DVec3| {
        let near = DVec3::splat(0.2);
        c.cmpge(lo - near).all() && c.cmple(hi + near).all()
    };
    assert!(boxes[0].corners.into_iter().all(within), "{lo} {hi}");
}

#[test]
fn what_is_not_saved_stays_loaded_and_is_named() {
    let (mut ws, mut disk, p, ids) = frame();
    let bolt = ws.components(p)[1].document.unwrap();
    ws.activate_document(bolt);
    ws.cx.doc.checkpoint();
    ws.cx.doc.state.properties.description = Some("changed".into());
    assert!(ws.cx.doc.is_modified());
    ws.activate_document(p);
    ws.sync_products();
    loading(&mut ws, 0, &ids[1..3]);
    assert_eq!(ws.components(p)[1].status, Status::Loaded);
    let said = ws.status_text.clone().unwrap_or_default();
    assert!(said.contains("Bolt.1, Bolt.2"), "{said}");
    // Saved: now it may go.
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    loading(&mut ws, 0, &ids[1..3]);
    assert_eq!(ws.components(p)[1].status, Status::Unloaded);
    // Undo asks for the file again.
    assert!(ws.run("undo"));
    disk.serve(&mut ws);
    ws.sync_products();
    assert_eq!(ws.components(p)[1].status, Status::Loaded);
}

#[test]
fn a_double_click_loads_it() {
    let (mut ws, mut disk, p, ids) = frame();
    loading(&mut ws, 0, &ids[3..]);
    assert!(ws.open_inside(ids[3], &[]));
    disk.serve(&mut ws);
    ws.sync_products();
    assert_eq!(ws.components(p)[3].status, Status::Loaded);
}

#[test]
fn a_rule_is_kept_with_the_product() {
    let (mut ws, _, p, _) = frame();
    ws.click_empty();
    assert!(ws.run("asm_loading"));
    let choice = FieldValue::Choice {
        options: &[],
        selected: 3,
    };
    ws.set_field("f_asm_loading_how", choice);
    ws.set_field_text("f_asm_loading_name", "bolt");
    ws.ok();
    ws.sync_products();
    let away = |s: &Status| *s == Status::Unloaded;
    let rows: Vec<bool> = ws.components(p).iter().map(|c| away(&c.status)).collect();
    assert_eq!(rows, [true, false, false, true]);
    let rule = ws.cx.doc.product().unwrap().load_rule.clone().unwrap();
    assert_eq!(rule.name, "bolt");
}

#[test]
fn a_stand_in_is_a_part_of_its_own() {
    let (mut ws, _, p, _) = frame();
    let (lo, hi) = bounds(&ws.assembly.shapes);
    let product = ws.cx.doc.meta.id.clone();
    ws.click_empty();
    assert!(ws.run("asm_stand_in"));
    ws.set_field("f_stand_in_cell", FieldValue::Length(1.0));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    assert_ne!(ws.active_document(), Some(p));
    assert!(ws.cx.doc.is_part() && ws.cx.doc.is_modified());
    let (low, high) = bounds(&ws.cx.build.shapes);
    assert!((low - lo).length() < 1e-9 && (high - hi).length() < 1e-9);
    let custom = &ws.cx.doc.state.properties.custom;
    assert!(custom.values().any(|v| *v == product), "{custom:?}");
}
