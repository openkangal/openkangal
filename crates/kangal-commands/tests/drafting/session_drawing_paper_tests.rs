// SPDX-License-Identifier: AGPL-3.0-or-later
//! The paper made when a drawing is released (docs/design/hand-over.md).

use super::drawn_parts::{block, drawing_of, front, lengthen_block, ok};
use crate::command::{FieldValue, FileRequest};
use crate::common::products::Disk;
use crate::vault_bridge::VOrder;
use crate::workspace::Workspace;

const VAULT: &str = "/vault";

/// The block, a drawing of it, both saved in a vault, the drawing in front.
fn in_a_vault() -> (Workspace, Disk) {
    let mut ws = drawing_of(|s| block(s, 60.0, 40.0, 20.0));
    front(&mut ws, 0, "1:1");
    let mut disk = Disk::new();
    ws.set_vault_user("mia", None);
    let attach = VOrder::Attach {
        directory: VAULT.into(),
        create: true,
    };
    ws.vault_run(attach).unwrap();
    disk.serve(&mut ws);
    assert!(ws.vault_open());
    let docs = ws.vault_active_tree();
    assert_eq!(docs.len(), 2);
    let save = VOrder::Save {
        docs,
        comment: String::new(),
        folder: "/w".into(),
    };
    ws.vault_run(save).unwrap();
    disk.serve(&mut ws);
    (ws, disk)
}

fn item(ws: &mut Workspace, kind: &str) -> String {
    let all = ws.vault_search("", None);
    let found = all.iter().find(|i| i.kind == kind);
    found.expect(kind).id.clone()
}

fn promote(ws: &mut Workspace, kind: &str) -> Result<String, String> {
    let id = item(ws, kind);
    ws.vault_run(VOrder::Promote {
        id,
        with_links: false,
    })
}

fn paper(ws: &mut Workspace, letter: Option<&str>) -> Result<Vec<u8>, String> {
    let id = item(ws, "drawing");
    ws.vault_run(VOrder::Paper {
        id,
        letter: letter.map(str::to_owned),
    })?;
    match ws.take_file_request() {
        Some(FileRequest::Export {
            extension: "pdf",
            bytes,
            ..
        }) => Ok(bytes),
        other => panic!("{other:?}"),
    }
}

fn holds(pdf: &[u8], text: &str) -> bool {
    pdf.windows(text.len()).any(|w| w == text.as_bytes())
}

#[test]
fn a_released_drawing_has_a_paper_and_one_not_released_has_none() {
    let (mut ws, _disk) = in_a_vault();
    assert!(ws.run("drawing_export_pdf"));
    let Some(FileRequest::Export { bytes, .. }) = ws.take_file_request() else {
        panic!("a PDF");
    };
    assert!(holds(&bytes, "Revision A, In Work"));
    for _ in 0..2 {
        promote(&mut ws, "part").unwrap();
    }
    promote(&mut ws, "drawing").unwrap();
    assert!(paper(&mut ws, None).is_err());
    let note = promote(&mut ws, "drawing").unwrap();
    assert!(note.contains("its paper is kept"), "{note}");
    let first = paper(&mut ws, None).unwrap();
    assert!(first.starts_with(b"%PDF"));
    assert!(holds(&first, "Revision A, Released, "), "no state in it");
    // It is the same file ever after, and the vault is sound.
    assert_eq!(paper(&mut ws, Some("A")).unwrap(), first);
    assert!(paper(&mut ws, Some("B")).is_err());
    let note = ws.vault_run(VOrder::Verify).unwrap();
    assert!(note.contains(", 0 fault(s)"), "{note}");
}

#[test]
fn a_drawing_behind_its_part_is_not_released_and_a_new_part_names_it() {
    let (mut ws, mut disk) = in_a_vault();
    for _ in 0..2 {
        promote(&mut ws, "part").unwrap();
        promote(&mut ws, "drawing").unwrap();
    }
    // The part is revised and changed, its drawing is not.
    let id = item(&mut ws, "part");
    let revise = VOrder::Revise {
        id,
        folder: "/w".into(),
    };
    ws.vault_run(revise).unwrap();
    disk.serve(&mut ws);
    lengthen_block(&mut ws);
    let docs = vec![ws.active_document().unwrap()];
    let check_in = VOrder::CheckIn {
        docs,
        comment: String::new(),
        repin: false,
    };
    ws.vault_run(check_in).unwrap();
    disk.serve(&mut ws);
    promote(&mut ws, "part").unwrap();
    let note = promote(&mut ws, "part").unwrap();
    assert!(note.contains("still shows A"), "{note}");

    // The drawing is pinned to the new part without an update.
    let id = item(&mut ws, "drawing");
    let revise = VOrder::Revise {
        id,
        folder: "/w".into(),
    };
    ws.vault_run(revise).unwrap();
    disk.serve(&mut ws);
    let check_in = |ws: &mut Workspace, disk: &mut Disk| {
        let docs = vec![ws.active_document().unwrap()];
        let order = VOrder::CheckIn {
            docs,
            comment: String::new(),
            repin: true,
        };
        ws.vault_run(order).unwrap();
        disk.serve(ws);
    };
    check_in(&mut ws, &mut disk);
    promote(&mut ws, "drawing").unwrap();
    let why = promote(&mut ws, "drawing").unwrap_err();
    assert!(why.contains("not up to date"), "{why}");
    let state = ws.vault_search("", None);
    let drawing = state.iter().find(|i| i.kind == "drawing").unwrap();
    assert_eq!(drawing.state, kangal_vault::State::Frozen);
    // The paper of A is still there, that of B is not.
    assert!(paper(&mut ws, Some("A")).is_ok());
    assert!(paper(&mut ws, Some("B")).is_err());
}

#[test]
fn the_history_hands_the_paper_out() {
    let (mut ws, mut disk) = in_a_vault();
    for _ in 0..2 {
        promote(&mut ws, "part").unwrap();
        promote(&mut ws, "drawing").unwrap();
    }
    assert!(ws.run("vault_history"));
    disk.serve(&mut ws);
    let rows = ws.list_rows("f_vd_items");
    let texts: Vec<String> = rows.iter().map(|r| ws.list_row_text(r)).collect();
    let row = texts.iter().position(|t| t.starts_with("Drawing"));
    let select = |k, n| FieldValue::List {
        rows: n,
        selected: k,
    };
    ws.set_field("f_vd_items", select(row, rows.len()));
    disk.serve(&mut ws);
    ws.set_field("f_vd_history", select(Some(0), 1));
    ws.set_field("f_vd_paper", FieldValue::Button { enabled: true });
    let request = ws.take_file_request();
    assert!(
        matches!(request, Some(FileRequest::Export { .. })),
        "{request:?}"
    );
    ok(&mut ws);
}
