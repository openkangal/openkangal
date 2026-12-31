// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a product is not here (docs/design/assembly.md, "What is not
//! here"): every check and every sum over a product names it, and none says
//! that all is well for the parts it could not look at.

use super::asm_tools_tests::product;
use crate::command::{FieldValue, FileRequest};
use crate::common::products::{bolt, move_to, shaft, Disk};
use crate::product::{view_id, ComponentId};
use crate::session::Session;
use crate::workspace::{DocumentId, Workspace};
use glam::DVec3;

const PRODUCT: &str = "/work/parts/Frame.kproduct";

/// A part with nothing in it yet.
fn empty(_: &mut Session) {}

fn button(ws: &mut Workspace, key: &str) {
    ws.set_field(key, FieldValue::Button { enabled: true });
    assert!(ws.error.is_none(), "{key}: {:?}", ws.error);
}

/// What the open window says is not included.
fn not_included(ws: &Workspace) -> Vec<String> {
    let listed = ws
        .dialog()
        .expect("a window")
        .iter()
        .any(|f| f.key == "f_absent");
    let rows = ws.list_rows("f_absent");
    assert_eq!(
        listed,
        !rows.is_empty(),
        "the list is shown when it has rows"
    );
    rows.iter().map(|r| ws.list_row_text(r)).collect()
}

fn info(ws: &Workspace, key: &str) -> Option<&'static str> {
    let fields = ws.dialog().expect("a window");
    fields.iter().find(|f| f.key == key).map(|f| match f.value {
        FieldValue::Info(text) => text,
        ref other => panic!("{key} is {other:?}"),
    })
}

/// Two bolts far apart, a shaft and an empty part, opened again when the
/// file of the shaft is gone.
fn opened_without_the_shaft() -> (Workspace, Disk, DocumentId, Vec<ComponentId>) {
    let (mut ws, mut disk, _, ids) = product(
        &[
            ("Bolt", bolt as fn(&mut Session)),
            ("Shaft", shaft),
            ("Blank", empty),
        ],
        &["Bolt", "Bolt", "Shaft", "Blank"],
    );
    move_to(&mut ws, ids[1], DVec3::new(200.0, 0.0, 0.0));
    disk.save_as.push(PRODUCT.into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    disk.files.remove("/work/parts/Shaft.kpart");
    let mut ws = Workspace::empty();
    assert!(ws.opened(&disk.files[PRODUCT].clone(), Some(PRODUCT.into())));
    disk.serve(&mut ws);
    let p = ws.active_document().unwrap();
    let ids = ws.components(p).iter().map(|c| c.id).collect();
    (ws, disk, p, ids)
}

fn export(ws: &mut Workspace) -> String {
    match ws.take_file_request() {
        Some(FileRequest::Export { bytes, .. }) => String::from_utf8(bytes).unwrap(),
        other => panic!("no export but {other:?}"),
    }
}

#[test]
fn a_clash_check_names_what_it_could_not_check() {
    let (mut ws, _, _, ids) = opened_without_the_shaft();
    assert!(ws.run("asm_clash"));
    button(&mut ws, "f_clash_apply");
    assert_eq!(info(&ws, "f_clash_result"), Some("clash_none_of_checked"));
    let away = not_included(&ws);
    assert_eq!(away.len(), 2, "{away:?}");
    assert!(away[0].starts_with("Shaft.1: not loaded"), "{away:?}");
    assert!(away[1].starts_with("Blank.1: it has no body"), "{away:?}");
    // A file of the check says it too, though it has no conflict.
    button(&mut ws, "f_clash_export");
    let table = export(&mut ws);
    assert!(table.contains("\"Shaft.1\",\"\",Not checked"), "{table}");

    // Between the two bolts nothing is missing.
    ws.set_field(
        "f_clash_scope",
        FieldValue::Choice {
            options: &[],
            selected: 3,
        },
    );
    ws.click(view_id(ids[0], 0), false);
    ws.click(view_id(ids[1], 0), false);
    button(&mut ws, "f_clash_apply");
    assert_eq!(info(&ws, "f_clash_result"), Some("clash_none"));
    assert!(not_included(&ws).is_empty());
}

/// The answer kept with the product is not whole later either.
#[test]
fn a_kept_check_still_names_what_it_did_not_check() {
    let (mut ws, _, _, _) = opened_without_the_shaft();
    assert!(ws.run("asm_clash"));
    button(&mut ws, "f_clash_apply");
    ws.ok();
    assert!(ws.run("asm_clash"));
    assert_eq!(info(&ws, "f_clash_result"), Some("clash_none_of_checked"));
    assert_eq!(not_included(&ws).len(), 2);
}

#[test]
fn sums_and_cuts_and_lists_name_what_they_are_without() {
    let (mut ws, _, _, ids) = opened_without_the_shaft();
    for (command, count) in [
        ("measure_inertia", 2),
        ("asm_sectioning", 2),
        ("asm_bill", 1),
    ] {
        ws.click_empty();
        assert!(ws.run(command), "{command}");
        ws.sync_products();
        let away = not_included(&ws);
        assert_eq!(away.len(), count, "{command}: {away:?}");
        assert!(away[0].starts_with("Shaft.1: "), "{command}: {away:?}");
        ws.cancel();
    }
    // Of one bolt the mass is whole.
    ws.click_empty();
    assert!(ws.run("measure_inertia"));
    ws.click(view_id(ids[0], 0), false);
    assert!(not_included(&ws).is_empty());
}

/// Once the document is there, the answer is whole again.
#[test]
fn a_component_that_comes_back_is_no_longer_named() {
    let (mut ws, mut disk, p, _) = opened_without_the_shaft();
    let absent = |ws: &Workspace| ws.document(p).unwrap().cx.constraints.absent.len();
    assert_eq!(absent(&ws), 2);
    // The empty part gets a body, the shaft another document.
    let blank = ws.find("Blank").expect("open");
    ws.activate_document(blank);
    bolt(&mut ws);
    ws.sync_products();
    assert_eq!(absent(&ws), 1);
    disk.serve(&mut ws);
}
