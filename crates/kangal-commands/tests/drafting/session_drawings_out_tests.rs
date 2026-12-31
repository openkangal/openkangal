// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > All Drawings (docs/design/hand-over.md, "All drawings in one run").

use super::drawn_parts::{front, ok};
use crate::command::{FieldValue, FileRequest};
use crate::common::products::{insert, saved_parts, Disk};
use crate::workspace::Workspace;

const WRITE: FieldValue = FieldValue::Button { enabled: true };

/// A drawing of the part in front, saved beside the parts as `name`; closed
/// again when `close`.
fn drawn(ws: &mut Workspace, disk: &mut Disk, name: &str, close: bool) {
    assert!(ws.run("new_drawing"));
    ok(ws);
    front(ws, 0, "1:1");
    disk.save_as.push(format!("/work/parts/{name}.kdraw"));
    assert!(ws.run("save"));
    disk.serve(ws);
    if close {
        let id = ws.active_document().unwrap();
        ws.close_document(id, true).unwrap();
    }
}

/// A product of Bracket, Shaft and Bolt in front: a drawing of the Bracket
/// is open, one of the Shaft lies beside the parts, the Bolt has none.
fn product() -> (Workspace, Disk) {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    let part = |ws: &Workspace, name: &str| {
        let docs = ws.documents();
        docs.iter().find(|d| d.name == name).expect(name).id
    };
    for (name, drawing, close) in [("Shaft", "D-shaft", true), ("Bracket", "D-bracket", false)] {
        let id = part(&ws, name);
        ws.activate_document(id);
        drawn(&mut ws, &mut disk, drawing, close);
    }
    assert!(ws.run("new_product"));
    insert(
        &mut ws,
        &disk,
        &[
            "/work/parts/Bracket.kpart",
            "/work/parts/Shaft.kpart",
            "/work/parts/Bolt.kpart",
        ],
    );
    disk.save_as.push("/work/parts/Box.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    (ws, disk)
}

fn texts(ws: &Workspace, key: &str) -> Vec<String> {
    let rows = ws.list_rows(key);
    rows.iter().map(|r| ws.list_row_text(r)).collect()
}

#[test]
fn every_drawing_of_a_product_goes_out_and_the_table_says_what_is_missing() {
    let (mut ws, mut disk) = product();
    assert!(ws.run("export_drawings"), "{:?}", ws.error);
    disk.serve(&mut ws);
    let found = texts(&ws, "f_dwo_found");
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found
        .iter()
        .any(|r| r.contains("[Bracket]") && r.ends_with("open")));
    assert!(found
        .iter()
        .any(|r| r.contains("[Shaft]") && r.ends_with("D-shaft.kdraw")));
    assert_eq!(texts(&ws, "f_dwo_without").last().unwrap(), "Bolt");
    ws.set_field("f_dwo_dxf", FieldValue::Bool(true));
    ws.set_field("f_dwo_write", WRITE);
    let Some(FileRequest::ExportFiles { files }) = ws.take_file_request() else {
        panic!("files");
    };
    let ending = |e: &str| files.iter().filter(|f| f.0.ends_with(e)).count();
    assert_eq!((ending(".pdf"), ending(".dxf"), files.len()), (2, 2, 5));
    let mut names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 5, "a name given twice");
    let table = files.iter().find(|f| f.0.ends_with(".csv")).unwrap();
    let table = String::from_utf8(table.1.clone()).unwrap();
    assert!(table.lines().any(|l| l == "Bolt,,,no drawing"), "{table}");
    let rows = texts(&ws, "f_dwo_result");
    // The two drawings, the product itself and the Bolt.
    assert_eq!(rows.len(), 4, "{rows:?}");
    ok(&mut ws);
}

#[test]
fn a_drawing_taken_out_is_not_written_and_one_behind_is_told() {
    let (mut ws, mut disk) = product();
    let docs = ws.documents();
    let of = |name: &str| docs.iter().find(|d| d.name == name).unwrap().id;
    let (bracket, front) = (of("Bracket"), ws.active_document().unwrap());
    ws.activate_document(bracket);
    super::drawn_parts::lengthen_block(&mut ws);
    ws.activate_document(front);
    assert!(ws.run("export_drawings"));
    disk.serve(&mut ws);
    let shaft = texts(&ws, "f_dwo_found");
    let shaft = shaft.iter().position(|r| r.contains("[Shaft]"));
    let list = FieldValue::List {
        rows: 2,
        selected: shaft,
    };
    ws.set_field("f_dwo_found", list);
    ws.set_field("f_dwo_write", WRITE);
    let Some(FileRequest::ExportFiles { files }) = ws.take_file_request() else {
        panic!("files");
    };
    assert_eq!(files.len(), 2, "the drawing and the table");
    let rows = texts(&ws, "f_dwo_result");
    assert!(rows[0].contains("not up to date"), "{rows:?}");
    // The open drawing itself is as it was: still behind.
    ok(&mut ws);
    let drawing = ws.documents();
    let drawing = drawing.iter().find(|d| d.name == "D-bracket").unwrap().id;
    ws.activate_document(drawing);
    assert!(ws.drawing_out_of_date());
}
