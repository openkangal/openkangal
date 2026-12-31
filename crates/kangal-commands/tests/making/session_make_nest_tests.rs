// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nest on Sheets, driven like a user (docs/design/nesting.md): how many
//! sheets, the file of one, and the share the price then counts with.

use crate::command::{FieldValue, FileRequest};
use crate::parts;
use crate::session::Session;
use glam::DVec2;
use kangal_kernel::draw2d::{LineType, Prim};

/// A plate 100 x 50, 2 thick, with a hole of 20.
fn plate() -> Session {
    let mut s = Session::new();
    parts::run(&mut s, "sm_parameters");
    parts::length(&mut s, "f_sm_thickness", 2.0);
    s.ok();
    parts::sketch_on(&mut s, "xy plane");
    parts::rectangle(&mut s, DVec2::ZERO, DVec2::new(100.0, 50.0));
    parts::circle(&mut s, DVec2::new(50.0, 25.0), 10.0);
    let base = parts::exit(&mut s);
    s.click_empty();
    parts::run(&mut s, "sm_wall");
    s.click(base, false);
    parts::ok(&mut s, "wall");
    s.click_empty();
    s
}

#[test]
fn plates_are_laid_and_written_for_the_cutter() {
    let mut s = plate();
    parts::run(&mut s, "make_nest");
    assert_eq!(s.error, None);
    for (key, v) in [
        ("f_nest_length", 440.0),
        ("f_nest_width", 230.0),
        ("f_nest_gap", 10.0),
        ("f_nest_border", 5.0),
    ] {
        parts::length(&mut s, key, v);
    }
    // Between the borders lie 430 x 220. Upright, seven columns of 50 with gaps of 10 take
    // 410 and two rows of 100 take 210: 14 on a sheet, twenty need two. Level it would be
    // four by three. With half a gap round each plate, 440 x 230 over 110 x 60 is 15.3: 16
    // go on in no way.
    s.set_field_text("f_nest_parts[#0,#1]", "20");
    assert_eq!(s.error, None);
    let rows = s.list_rows("f_nest_sheets");
    assert_eq!(rows.len(), 2);
    let said = s.field_text("f_nest_said");
    assert!(said.contains("2 sheets") && said.contains("10"), "{said}");
    s.press("f_nest_save");
    assert_eq!(s.error, None);
    let Some(FileRequest::Export {
        bytes, extension, ..
    }) = s.cx.file_request.take()
    else {
        panic!("no file");
    };
    assert_eq!(extension, "dxf");
    let read = crate::export::dxf_import::read(&bytes).unwrap();
    let holes: Vec<DVec2> = (read.strokes.iter())
        .filter_map(|k| match k.prim {
            Prim::Circle { center, .. } => Some(center),
            _ => None,
        })
        .collect();
    assert_eq!(holes.len(), 14);
    // Every hole in the middle of its plate, on the sheet.
    for c in &holes {
        let on =
            |v: f64, half: f64, whole: f64| v > 5.0 + half - 1e-3 && v < whole - 5.0 - half + 1e-3;
        assert!(on(c.x, 25.0, 440.0) && on(c.y, 25.0, 230.0), "{c}");
    }
    // The edge of the stock is not on the layer that is cut.
    let edge = read
        .strokes
        .iter()
        .filter(|k| k.pen.line == LineType::Phantom);
    assert!(edge.count() >= 1);
}

#[test]
fn the_price_takes_the_share_of_the_layout() {
    let mut s = plate();
    parts::run(&mut s, "make_nest");
    parts::length(&mut s, "f_nest_length", 200.0);
    parts::length(&mut s, "f_nest_width", 100.0);
    parts::length(&mut s, "f_nest_gap", 0.0);
    parts::length(&mut s, "f_nest_border", 0.0);
    s.set_field_text("f_nest_parts[#0,#1]", "2");
    // Two of 100 x 50 on the half of the sheet: all of what is cut off.
    s.press("f_nest_share");
    assert_eq!(s.error, None);
    s.ok();
    parts::run(&mut s, "make_shop");
    let FieldValue::Table { rows, .. } = parts::row(&s, "f_make_values") else {
        panic!("a table");
    };
    assert!(rows > 0);
    let shop = s.cx.options.value(&kangal_cmd_make::settings::SHOP);
    let said = format!("{shop:?}");
    assert!(
        said.contains("sheet_nest") && said.contains("100"),
        "{said}"
    );
}
