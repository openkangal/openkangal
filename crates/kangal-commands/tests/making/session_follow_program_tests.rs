// SPDX-License-Identifier: AGPL-3.0-or-later
//! A finished program read back and followed, driven through the session like a
//! user (docs/design/tool-paths.md, "The program followed").

use crate::command::{FieldValue, FileRequest};
use crate::session::Session;
use glam::DVec3;
use kangal_paths::moves::{Coolant, Move};
use kangal_paths::words::{write, Control};

/// A slot 10 wide and 4 deep along X at Y 30, over a piece of 100 x 60 x 20.
fn slot() -> String {
    let rapid = |x: f64, z: f64| Move::Rapid(DVec3::new(x, 30.0, z));
    let line = |x: f64| Move::Line {
        to: DVec3::new(x, 30.0, -4.0),
        feed: 200.0,
    };
    let moves = [
        Move::Tool {
            number: 3,
            name: "Cutter 10.000".into(),
            turns: 3000.0,
            coolant: Coolant::None,
        },
        rapid(-10.0, 20.0),
        rapid(-10.0, 2.0),
        line(-10.0),
        line(110.0),
        rapid(110.0, 20.0),
    ];
    write(&moves, "Block", &Control::default()).unwrap()
}

fn opened(text: &str) -> Session {
    let mut s = Session::new();
    assert!(s.run("make_follow_program"));
    s.press("f_fol_open");
    let Some(FileRequest::Text { field, .. }) = s.cx.file_request.take() else {
        panic!("it asks for no file");
    };
    s.text_file(field, "C:/work/block.nc", text);
    assert_eq!(s.error, None);
    assert_eq!(s.field_text("f_fol_file"), "block.nc");
    s
}

fn value(s: &Session, key: &str) -> Option<FieldValue> {
    let rows = s.dialog()?;
    rows.iter().find(|f| f.key == key).map(|f| f.value.clone())
}

#[test]
fn a_written_program_is_followed_and_a_clamp_is_met() {
    let mut s = opened(&slot());
    // The program names its cutter.
    assert_eq!(value(&s, "f_fol_across"), Some(FieldValue::Length(10.0)));
    for (key, text) in [
        ("f_fol_raw_x", "0 100"),
        ("f_fol_raw_y", "0 60"),
        ("f_fol_raw_z", "-20 0"),
        ("f_fol_table", "-20"),
    ] {
        s.set_field_text(key, text);
        assert_eq!(s.error, None, "{key}");
    }
    s.press("f_fol_follow");
    let said = s.field_text("f_fol_said");
    assert!(said.contains("Nothing meets"), "{said}");
    assert!(said.contains("the holder of T3"), "{said}");
    assert_eq!(value(&s, "f_fol_clashes"), None);
    // 3 beside the middle of a cutter that is 5 wide to each side.
    s.set_field_text("f_fol_clamps", "90 120 33 50 -20 10");
    s.press("f_fol_follow");
    let rows = s.list_rows("f_fol_clashes");
    assert_eq!(rows.len(), 1, "{}", s.field_text("f_fol_said"));
    let row = rows[0].text.clone().unwrap_or_default();
    let cells: Vec<&str> = row.split('\t').collect();
    assert_eq!((cells[1], cells[2]), ("T3", "clamp 1"), "{row}");
    assert!(cells[3].starts_with('2'), "{row}");
    assert!(!s.chart("f_tpa_picture").series.is_empty());
    s.set_field_text("f_fol_clamps", "90 120 33");
    assert_eq!(s.error, Some("err_fol_clamps"));
}

#[test]
fn unknown_words_are_named_and_nothing_is_followed() {
    let s = opened("G21 G90\nT1 M6\nG41 D1\nG0 X1 Y1 Z5\nM98 P12\n");
    let said = s.field_text("f_fol_said");
    assert!(said.contains("Line 3: G41 is not known"), "{said}");
    assert!(said.contains("Line 5: M98 is not known"), "{said}");
    assert_eq!(value(&s, "f_fol_follow"), None);
}

#[test]
fn a_tool_without_a_size_is_asked_for() {
    let text = "T5 M6\nG0 X0 Y0 Z5\nG1 Z-1 F100\n";
    let mut s = opened(text);
    s.press("f_fol_follow");
    let said = s.field_text("f_fol_said");
    assert!(said.contains("diameter of tool 5"), "{said}");
    s.set_field("f_fol_across", FieldValue::Length(6.0));
    s.press("f_fol_follow");
    let said = s.field_text("f_fol_said");
    assert!(said.contains("Nothing meets"), "{said}");
}
