// SPDX-License-Identifier: AGPL-3.0-or-later
//! PDF of Sheets (docs/design/drafting.md, section 5).

use super::drawn_parts::{block, choose, drawing_of, front, ok, tick};
use crate::command::FileRequest;
use crate::workspace::Workspace;

/// A drawing with three sheets, the block on the first one.
fn three_sheets() -> Workspace {
    let mut ws = drawing_of(|s| block(s, 60.0, 40.0, 20.0));
    front(&mut ws, 0, "1:1");
    for _ in 0..2 {
        assert!(ws.run("drw_new_sheet"));
        if ws.active_id().is_some() {
            ok(&mut ws);
        }
    }
    assert_eq!(ws.cx.doc.drawing().unwrap().sheets.len(), 3);
    ws
}

fn pages(bytes: &[u8]) -> usize {
    String::from_utf8_lossy(bytes)
        .matches("/Type /Page /Parent")
        .count()
}

/// The colours a PDF sets, each once.
fn colours(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out: Vec<String> = (3..words.len())
        .filter(|i| matches!(words[*i], "rg" | "RG"))
        .map(|i| words[i - 3..i].join(" "))
        .collect();
    out.sort();
    out.dedup();
    out
}

#[test]
fn two_sheets_of_three_go_into_one_file_in_black() {
    let mut ws = three_sheets();
    let number = &mut ws.cx.doc.state.properties;
    number.part_number = Some("D-100".into());
    number.custom.insert("Revision".into(), "B".into());
    let before = ws.cx.doc.undo_depth();
    assert!(ws.run("drw_export_pdf"), "{:?}", ws.error);
    assert_eq!(ws.field_text("f_drw_pdf_name"), "D-100 B");
    choose(&mut ws, "f_drw_pdf_which", 2);
    ws.set_field_text("f_drw_pdf_numbers", "1, 7");
    assert_eq!(ws.error, Some("err_drw_pdf_numbers"));
    ws.set_field_text("f_drw_pdf_numbers", "3, 1");
    assert_eq!(ws.field_text("f_drw_pdf_numbers"), "1, 3");
    let rows = ws.list_rows("f_drw_pdf_sheets");
    let taken: Vec<bool> = rows.iter().map(|r| r.key == "drw_pdf_in").collect();
    assert_eq!(taken, [true, false, true]);
    tick(&mut ws, "f_drw_pdf_black");
    ok(&mut ws);
    let Some(FileRequest::Export {
        name,
        extension,
        bytes,
    }) = ws.take_file_request()
    else {
        panic!("one file");
    };
    assert_eq!((name.as_str(), extension), ("D-100 B", "pdf"));
    assert_eq!(pages(&bytes), 2);
    assert_eq!(colours(&bytes), ["0 0 0"]);
    assert_eq!(ws.cx.doc.undo_depth(), before);

    // A file for each sheet; black is kept, the choice of sheets is not.
    assert!(ws.run("drw_export_pdf"));
    choose(&mut ws, "f_drw_pdf_files", 1);
    ok(&mut ws);
    let Some(FileRequest::ExportFiles { files }) = ws.take_file_request() else {
        panic!("a file for each sheet");
    };
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "D-100 B Sheet.1.pdf",
            "D-100 B Sheet.2.pdf",
            "D-100 B Sheet.3.pdf"
        ]
    );
    for (_, bytes) in &files {
        assert_eq!((pages(bytes), colours(bytes)), (1, vec!["0 0 0".into()]));
    }

    // The short way asks nothing and writes every sheet.
    assert!(ws.run("drawing_export_pdf"));
    let Some(FileRequest::Export { bytes, .. }) = ws.take_file_request() else {
        panic!("the whole drawing");
    };
    assert_eq!(pages(&bytes), 3);
}
