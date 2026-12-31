// SPDX-License-Identifier: AGPL-3.0-or-later
//! Part numbers apart from file names (docs/design/part-number.md):
//! instances are named after the part number, the tree
//! shows it, a document without one shows its file name, Rename and Properties
//! change it (refused when another document of the product has it), and
//! Existing Component asks how to settle a part number in use.

use crate::command::FieldValue;
use crate::common::products::{bolt, insert, instances, Disk};
use crate::product::{self, root_item, view_id};
use crate::workspace::Workspace;
use serde_json::Value;

/// A part saved as /work/parts/`file`.kpart, with part number `pn` typed
/// in File > Properties (none: its file name).
fn part(ws: &mut Workspace, disk: &mut Disk, file: &str, pn: Option<&str>) {
    ws.new_document();
    bolt(ws);
    if let Some(pn) = pn {
        assert!(ws.run("properties"));
        ws.set_field_text("f_prop_part_number", pn);
        ws.ok();
        assert!(ws.error.is_none(), "{:?}", ws.error);
        assert_eq!(ws.cx.doc.state.properties.part_number.as_deref(), Some(pn));
    }
    disk.save_as.push(format!("/work/parts/{file}.kpart"));
    assert!(ws.run("save"));
    disk.serve(ws);
}

fn tree(ws: &Workspace) -> Vec<String> {
    ws.product_tree().into_iter().map(|r| r.text).collect()
}

fn press(ws: &mut Workspace, key: &str) {
    ws.set_field(key, FieldValue::Button { enabled: true });
}

#[test]
fn part_numbers_name_instances_and_change_in_their_documents() {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    part(&mut ws, &mut disk, "Bracket", Some("BRK-001"));
    part(&mut ws, &mut disk, "Bolt", None);
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    let files = [
        "/work/parts/Bracket.kpart",
        "/work/parts/Bolt.kpart",
        "/work/parts/Bolt.kpart",
    ];
    assert_eq!(insert(&mut ws, &disk, &files), 3);
    ws.sync_products();
    // Named after the part number; a part without one shows its file
    // name.
    assert_eq!(instances(&ws, p), ["BRK-001.1", "Bolt.1", "Bolt.2"]);
    let rows = tree(&ws);
    assert_eq!(rows[0], "Product1");
    assert!(rows.contains(&"BRK-001 (BRK-001.1)".to_owned()), "{rows:?}");
    assert!(rows.contains(&"Bolt (Bolt.2)".to_owned()), "{rows:?}");
    let ids: Vec<_> = ws.components(p).iter().map(|c| c.id).collect();

    // Rename: the bolt's part number changes in the bolt's document;
    // both instances show it, their names stay.
    ws.click_empty();
    assert!(ws.run("asm_rename"));
    ws.click(view_id(ids[1], 0), false);
    assert_eq!(ws.field_text("f_part_number"), "Bolt");
    ws.set_field_text("f_part_number", "BRK-001");
    ws.ok();
    assert_eq!(ws.error, Some("err_part_number_taken"));
    ws.set_field_text("f_part_number", "BLT-M8");
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    let bolt_doc = ws.components(p)[1].document.unwrap();
    assert_eq!(
        ws.document(bolt_doc)
            .unwrap()
            .cx
            .doc
            .state
            .properties
            .part_number
            .as_deref(),
        Some("BLT-M8")
    );
    assert!(ws.document(bolt_doc).unwrap().cx.doc.is_modified());
    assert_eq!(instances(&ws, p), ["BRK-001.1", "Bolt.1", "Bolt.2"]);
    let rows = tree(&ws);
    assert!(rows.contains(&"BLT-M8 (Bolt.1)".to_owned()), "{rows:?}");
    assert!(rows.contains(&"BLT-M8 (Bolt.2)".to_owned()), "{rows:?}");
    // A new instance takes the new part number.
    ws.click_empty();
    assert_eq!(insert(&mut ws, &disk, &["/work/parts/Bolt.kpart"]), 1);
    assert_eq!(instances(&ws, p).last().unwrap(), "BLT-M8.1");

    // The product's own part number, on its top row.
    ws.click_empty();
    assert!(ws.run("asm_rename"));
    ws.click(root_item(), false);
    assert!(ws
        .dialog()
        .unwrap()
        .iter()
        .all(|f| f.key != "f_instance_name"));
    assert_eq!(ws.field_text("f_part_number"), "Product1");
    ws.set_field_text("f_part_number", "ASM-100");
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    assert_eq!(tree(&ws)[0], "ASM-100");

    // Saved: the product and the links carry the part numbers apart from the
    // names.
    disk.save_as.push("/work/Gearbox.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    let file: Value = serde_json::from_str(&disk.files["/work/Gearbox.kproduct"]).unwrap();
    assert_eq!(file["version"], product::FORMAT_VERSION);
    assert_eq!(file["document"]["name"], "Gearbox");
    assert_eq!(file["document"]["part_number"], "ASM-100");
    let links = file["document"]["documents"].as_array().unwrap();
    let of = |name: &str| {
        links
            .iter()
            .find(|l| l["name"] == name)
            .map(|l| l["part_number"].clone())
            .unwrap()
    };
    assert_eq!(of("Bracket"), "BRK-001");
    assert_eq!(of("Bolt"), "BLT-M8");
    // The bolt was saved with its new part number.
    let bolt: Value = serde_json::from_str(&disk.files["/work/parts/Bolt.kpart"]).unwrap();
    assert_eq!(bolt["document"]["properties"]["part_number"], "BLT-M8");
}

#[test]
fn existing_component_with_a_part_number_in_use_asks_how_to_settle_it() {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    part(&mut ws, &mut disk, "Bracket", Some("BRK-001"));
    part(&mut ws, &mut disk, "Other", Some("BRK-001"));
    part(&mut ws, &mut disk, "Copy", Some("BRK-001"));
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    assert_eq!(insert(&mut ws, &disk, &["/work/parts/Bracket.kpart"]), 1);
    ws.sync_products();

    // Other has the same part number: the panel asks, nothing goes in yet.
    ws.click_empty();
    assert_eq!(insert(&mut ws, &disk, &["/work/parts/Other.kpart"]), 0);
    assert_eq!(ws.active_id(), Some("asm_part_number_conflict"));
    assert!(ws.field_text("f_pnc_what").contains("Other"));
    assert!(ws.field_text("f_pnc_what").contains("BRK-001"));
    assert_eq!(ws.field_text("f_pnc_new"), "BRK-001-2");
    ws.set_field_text("f_pnc_new", "BRK-001");
    press(&mut ws, "f_pnc_rename");
    assert_eq!(ws.error, Some("err_part_number_taken"));
    ws.set_field_text("f_pnc_new", "BRK-002");
    press(&mut ws, "f_pnc_rename");
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    assert_eq!(ws.active_id(), None);
    assert_eq!(instances(&ws, p), ["BRK-001.1", "BRK-002.1"]);
    let other = ws.components(p)[1].document.unwrap();
    assert_eq!(
        ws.document(other)
            .unwrap()
            .cx
            .doc
            .state
            .properties
            .part_number
            .as_deref(),
        Some("BRK-002")
    );

    // Copy too: keep the existing document, an instance of Bracket goes
    // in.
    ws.click_empty();
    assert_eq!(insert(&mut ws, &disk, &["/work/parts/Copy.kpart"]), 0);
    assert_eq!(ws.active_id(), Some("asm_part_number_conflict"));
    press(&mut ws, "f_pnc_keep");
    ws.sync_products();
    assert_eq!(instances(&ws, p), ["BRK-001.1", "BRK-002.1", "BRK-001.2"]);
    assert_eq!(
        ws.components(p)[2].document_id,
        ws.components(p)[0].document_id
    );

    // Cancel: nothing goes in.
    ws.click_empty();
    assert_eq!(insert(&mut ws, &disk, &["/work/parts/Copy.kpart"]), 0);
    assert_eq!(ws.active_id(), Some("asm_part_number_conflict"));
    ws.cancel();
    ws.sync_products();
    assert_eq!(ws.active_id(), None);
    assert_eq!(instances(&ws, p).len(), 3);
    // The same document again is no conflict: another instance.
    ws.click_empty();
    assert_eq!(insert(&mut ws, &disk, &["/work/parts/Bracket.kpart"]), 1);
    assert_eq!(instances(&ws, p).last().unwrap(), "BRK-001.3");
}

#[test]
fn properties_refuses_a_part_number_another_document_of_the_product_has() {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    part(&mut ws, &mut disk, "Bracket", Some("BRK-001"));
    part(&mut ws, &mut disk, "Bolt", None);
    assert!(ws.run("new_product"));
    let files = ["/work/parts/Bracket.kpart", "/work/parts/Bolt.kpart"];
    assert_eq!(insert(&mut ws, &disk, &files), 2);
    ws.sync_products();
    // The product's Properties: its part number is the product's name.
    assert!(ws.run("properties"));
    assert_eq!(ws.field_text("f_prop_part_number"), "Product1");
    ws.set_field_text("f_prop_part_number", "BRK-001");
    ws.ok();
    assert_eq!(ws.error, Some("err_part_number_taken"));
    ws.set_field_text("f_prop_part_number", "  ");
    ws.ok();
    assert_eq!(ws.error, Some("err_part_number_empty"));
    ws.set_field_text("f_prop_part_number", "ASM-7");
    ws.ok();
    assert!(ws.error.is_none());
    assert_eq!(
        ws.cx.doc.state.properties.part_number.as_deref(),
        Some("ASM-7")
    );
    // Undo takes it back.
    assert!(ws.run("undo"));
    assert_eq!(ws.cx.doc.state.properties.part_number, None);
}
