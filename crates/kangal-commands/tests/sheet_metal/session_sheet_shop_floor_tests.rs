// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a shop is told of a sheet besides its outline and its bends
//! (docs/design/sheet-order.md): marks and stamps in the file for the cutter,
//! and the folds of a transition in the table of bends.

use super::sheet_options_tests::{plate, sketch};
use super::sheet_rolled_tests::square_to_round;
use super::sheet_stamps_tests::dimples;
use crate::command::{FieldValue, FileRequest};
use crate::parts;
use crate::sketch::SketchEntity;
use crate::workspace::Workspace;
use glam::DVec2;

const PRESS: FieldValue = FieldValue::Button { enabled: true };

fn texts(ws: &Workspace, key: &str) -> Vec<String> {
    let rows = ws.list_rows(key);
    rows.iter().map(|r| ws.list_row_text(r)).collect()
}

fn new_part() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    ws
}

/// The files the order writes: their names and texts.
fn written(ws: &mut Workspace) -> Vec<(String, String)> {
    ws.set_field("f_sho_write", PRESS);
    assert_eq!(ws.error, None);
    let Some(FileRequest::ExportFiles { files }) = ws.take_file_request() else {
        panic!("files");
    };
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    files.into_iter().map(|(n, b)| (n, text(b))).collect()
}

/// How many entities of `file` lie on `layer`.
fn on(file: &str, layer: &str) -> usize {
    let entities = &file[file.find("ENTITIES").unwrap()..];
    entities.lines().filter(|l| l.trim() == layer).count()
}

#[test]
fn marks_and_stamps_go_to_the_cutter_on_their_layers() {
    let mut ws = new_part();
    plate(&mut ws, 200.0, 100.0, 0);
    // A plain plate: nothing is said of it.
    assert!(ws.run("make_sheet_files"), "{:?}", ws.error);
    assert!(texts(&ws, "f_sho_beside").is_empty());
    ws.cancel();
    dimples(&mut ws, &[(50.0, 50.0)]);
    let line = SketchEntity::Line {
        a: DVec2::new(100.0, 20.0),
        b: DVec2::new(180.0, 20.0),
    };
    let point = SketchEntity::Point {
        p: DVec2::new(140.0, 80.0),
    };
    let drawn = sketch(&mut ws, vec![line, point]);
    ws.click_empty();
    assert!(ws.run("sm_mark"));
    ws.click(drawn, false);
    ws.set_field_text("f_sm_mark_text", "A 12");
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.cx.build.errors, vec![]);
    ws.click_empty();

    assert!(ws.run("make_sheet_files"), "{:?}", ws.error);
    let said = texts(&ws, "f_sho_beside");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("stamps to be pressed: 1"), "{said:?}");
    assert!(said[0].contains("marks to be engraved, not cut: 1"));
    ws.set_field_text("f_sho_layer_mark", "ENGRAVE");
    let files = written(&mut ws);
    let file = &files[0].1;
    // The line and the letters; the rim, its cross and what it is.
    assert_eq!(on(file, "ENGRAVE"), 2);
    assert!(on(file, "STAMP") >= 4);
    // Four sides are cut, no opening.
    assert_eq!((on(file, "OUTER"), on(file, "INNER")), (4, 0));
    assert!(file.contains("UP 5") && file.contains("A 12"));
    let list = &files[1].1;
    assert!(list.contains("stamps to be pressed: 1"), "{list}");

    // From the other side the stamp goes down; the mark changes its side.
    let below = |ws: &Workspace| texts(ws, "f_sho_beside")[0].contains("lies below");
    let before = below(&ws);
    ws.set_field("f_sho_turned", FieldValue::Bool(true));
    assert_ne!(before, below(&ws));
    assert!(written(&mut ws)[0].1.contains("DOWN 5"));
}

#[test]
fn the_folds_of_a_transition_are_in_the_table() {
    let mut ws = new_part();
    let id = square_to_round(&mut ws);
    ws.click_empty();
    let body = ws.cx.build.shapes[0].feature;
    let flat = ws.flat_pattern(body).unwrap();
    let formed = flat.part.formed.clone().expect("a formed sheet");
    assert!(ws.run("make_bend_table"), "{:?}", ws.error);
    let rows = texts(&ws, "f_bent_rows");
    assert_eq!(rows.len(), 20, "{rows:?}");
    for (row, line) in rows.iter().zip(&formed.lines) {
        let cells: Vec<&str> = row.split('\t').collect();
        let number = |i: usize| cells[i].parse::<f64>().unwrap();
        assert!((number(3) - line.turn.abs().to_degrees()).abs() < 0.01);
        let long = line.ends[0].distance(line.ends[1]);
        assert!((number(6) - long).abs() < 0.01, "{row}");
        // No deduction, and the flat lies on both sides of the line.
        assert_eq!(cells[7], "-", "{row}");
        assert!(number(8) > 0.0 && number(9) > 0.0, "{row}");
    }
    assert!(ws.field_text("f_bent_said").contains("not checked"));
    ws.set_field("f_bent_save", PRESS);
    assert!(ws.take_file_request().is_some());
    ws.cancel();

    // Folds are lines to bend along; what is rolled has none, and is named.
    assert!(ws.run("make_sheet_files"), "{:?}", ws.error);
    assert!(texts(&ws, "f_sho_beside").is_empty());
    let files = written(&mut ws);
    let lines = on(&files[0].1, "BEND_UP") + on(&files[0].1, "BEND_DOWN");
    assert_eq!(lines, 20);
    ws.cancel();
    ws.activate(id);
    parts::choose(&mut ws, "f_sm_transition_form", "sm_transition_smooth");
    ws.ok();
    assert_eq!(ws.error, None);
    ws.click_empty();
    assert!(ws.run("make_sheet_files"), "{:?}", ws.error);
    assert!(texts(&ws, "f_sho_beside")[0].contains("to be rolled"));
}
