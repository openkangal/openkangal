// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two states of a drawing over each other, and its dimensions in a DXF file
//! (docs/design/hand-over.md).

use super::drawn_parts::{block, drawing_of, front, lengthen_block, ok, view};
use crate::command::{FieldValue, FileRequest};
use crate::drawing_compare::{compare, Side};
use crate::workspace::Workspace;
use glam::DVec3;

/// A block 100 long, a view of it at 1:2 and the dimension of its length.
fn dimensioned() -> (Workspace, u64) {
    let mut ws = drawing_of(|s| block(s, 100.0, 40.0, 10.0));
    let id = front(&mut ws, 0, "1:2");
    assert!(ws.run("drw_dimension"));
    super::drawn_parts::click(&mut ws, id, DVec3::new(50.0, 0.0, 10.0));
    ok(&mut ws);
    assert_eq!(view(&ws, id).dimensions[0].label(), "100");
    (ws, id)
}

fn side(ws: &Workspace, title: &str) -> Side {
    Side::of(&ws.cx.doc, &ws.cx.drawing, title.into()).unwrap()
}

#[test]
fn a_dimension_that_changed_is_one_row() {
    let (mut ws, id) = dimensioned();
    let old = side(&ws, "old");
    let same = compare(&old, &side(&ws, "again")).unwrap();
    assert_eq!(same.differing(), 0, "{:?}", same.sheets[0].rows(false));
    let drawing = ws.active_document().unwrap();
    let part = ws.documents()[0].id;
    ws.activate_document(part);
    lengthen_block(&mut ws);
    ws.activate_document(drawing);
    // As the window does between two events.
    ws.sync_products();
    assert!(ws.run("update"));
    assert_eq!(view(&ws, id).dimensions[0].label(), "110");
    let found = compare(&old, &side(&ws, "new")).unwrap();
    assert_eq!(found.differing(), 1);
    let rows = found.sheets[0].rows(false);
    let texts: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
    assert!(texts[0].ends_with(": 100 -> 110"), "{texts:?}");
    assert!(
        !texts[1..].iter().any(|t| t.contains("\"100\" ->")),
        "a text gone and a text come: {texts:?}"
    );
}

#[test]
fn a_moved_view_is_a_move_and_nothing_else_once_laid_on_the_old_one() {
    let (mut ws, id) = dimensioned();
    let old = side(&ws, "old");
    let v = ws.cx.doc.drawing_mut().unwrap().view_mut(id).unwrap();
    v.position[0] += 20.0;
    let found = compare(&old, &side(&ws, "new")).unwrap();
    let sheet = &found.sheets[0];
    assert!(sheet.can_lay());
    assert!(sheet.rows(false).len() > 1);
    let laid = sheet.rows(true);
    assert_eq!(laid.len(), 1, "{laid:?}");
    assert!(laid[0].text.ends_with("moved by 20, 0 mm"), "{laid:?}");
}

#[test]
fn two_open_drawings_are_compared_and_the_overlay_is_kept_as_pdf() {
    let (mut ws, _) = dimensioned();
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    front(&mut ws, 0, "1:2");
    let own = ws.drawing_sheet().unwrap();
    assert!(ws.run("compare_shapes"), "{:?}", ws.error);
    let rows = ws.list_rows("f_shc_older");
    let texts: Vec<String> = rows.iter().map(|r| ws.list_row_text(r)).collect();
    let of = |name: &str| texts.iter().position(|t| t.starts_with(name));
    for (key, name) in [("f_shc_older", "Drawing1"), ("f_shc_newer", "Drawing2")] {
        let selected = Some(of(name).expect(name));
        let rows = texts.len();
        ws.set_field(key, FieldValue::List { rows, selected });
    }
    ws.set_field("f_shc_compare", FieldValue::Button { enabled: true });
    assert!(ws.take_file_request().is_none());
    let state = ws.field_text("f_shc_state");
    assert!(state.contains("Drawing1 to Drawing2"), "{state}");
    assert!(!ws.list_rows("f_shd_changes").is_empty());
    assert_ne!(ws.drawing_sheet().unwrap(), own);
    ws.set_field("f_shd_pdf", FieldValue::Button { enabled: true });
    let request = ws.take_file_request();
    let Some(FileRequest::Export { bytes, .. }) = request else {
        panic!("{request:?}");
    };
    assert!(bytes.starts_with(b"%PDF"));
    ws.cancel();
    assert_eq!(ws.drawing_sheet().unwrap(), own);
}

#[test]
fn a_length_in_a_dxf_file_is_a_dimension_of_its_true_value() {
    let (mut ws, _) = dimensioned();
    assert!(ws.run("drawing_export_dxf"));
    let Some(FileRequest::Export { bytes, .. }) = ws.take_file_request() else {
        panic!("a DXF");
    };
    let text = String::from_utf8(bytes).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let value = |code: &str| {
        let pairs = lines.chunks_exact(2);
        let mut all = pairs.filter(|p| p[0] == code).map(|p| p[1].parse::<f64>());
        all.next().unwrap().unwrap()
    };
    let named = |kind: &str| lines.chunks_exact(2).filter(|p| *p == ["0", kind]).count();
    assert_eq!(named("DIMENSION"), 1);
    assert_eq!(value("144"), 2.0);
    // 42 is the length on the paper, here of the one dimension there is.
    let at = lines.chunks_exact(2).position(|p| p == ["0", "DIMENSION"]);
    let mut after = lines.chunks_exact(2).skip(at.unwrap());
    let drawn: f64 = after.find(|p| p[0] == "42").unwrap()[1].parse().unwrap();
    assert!((drawn - 50.0).abs() < 1e-9 && (drawn * value("144") - 100.0).abs() < 1e-9);
}
