// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet order, driven like a user (docs/design/sheet-order.md): the files
//! of a product's sheet metal with their counts, and the table of bends of a
//! part.

use crate::command::{FieldValue, FileRequest};
use crate::common::products::{insert, new_in, Disk};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::workspace::Workspace;
use glam::DVec2;
use kangal_kernel::draw2d::Prim;

const PRESS: FieldValue = FieldValue::Button { enabled: true };
const LENGTH: f64 = 100.0;
const WIDTH: f64 = 60.0;

/// A plate 100 x 60, 2 thick, with a hole of 20.
fn plate(s: &mut Session) {
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_thickness", FieldValue::Length(2.0));
    s.set_field("f_sm_bend_radius", FieldValue::Length(3.0));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    assert!(s.run("sketch"));
    let plane = crate::common::products::id_of(s, "xy plane");
    s.click(plane, false);
    let sketch = s.cx.active_sketch.expect("a sketch");
    let p = [(0.0, 0.0), (LENGTH, 0.0), (LENGTH, WIDTH), (0.0, WIDTH)].map(DVec2::from);
    for (i, a) in p.iter().enumerate() {
        let b = p[(i + 1) % 4];
        let line = SketchEntity::Line { a: *a, b };
        s.cx.doc.sketch_mut(sketch).unwrap().add(line);
    }
    let hole = SketchEntity::Circle {
        center: DVec2::new(50.0, 30.0),
        radius: 10.0,
    };
    s.cx.doc.sketch_mut(sketch).unwrap().add(hole);
    assert!(s.run("exit_sketch"));
    s.click_empty();
    assert!(s.run("sm_wall"));
    s.click(sketch, false);
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
}

/// The plate with a flange up on its right and one down on its left.
fn bracket(s: &mut Session) {
    plate(s);
    for (x, reverse) in [(LENGTH, false), (0.0, true)] {
        s.click_empty();
        assert!(s.run("sm_flange"));
        let shape = s.cx.build.shapes.last().unwrap().clone();
        let on = |p: glam::DVec3| (p.x - x).abs() < 1e-6 && (p.z - 2.0).abs() < 1e-6;
        let upper = |e: &kangal_kernel::brep::Edge| on(e.eval(e.t0)) && on(e.eval(e.t1));
        let edge = shape.solid.edges.iter().position(upper);
        let edge = edge.expect("the upper edge");
        let owner = shape.owner(&shape.edge_name(edge));
        s.click_sub(owner, SubRef::Edge(edge), false);
        s.set_field("f_sm_flange_length", FieldValue::Length(20.0));
        s.set_field("f_sm_flange_reverse", FieldValue::Bool(reverse));
        s.ok();
        assert_eq!(s.error, None);
    }
    s.click_empty();
}

fn texts(ws: &Workspace, key: &str) -> Vec<String> {
    let rows = ws.list_rows(key);
    rows.iter().map(|r| ws.list_row_text(r)).collect()
}

/// Two plates and three groups with two plates and a bolt each: eight plates.
fn product() -> Workspace {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    let parts: [(&str, fn(&mut Session)); 2] =
        [("Plate", plate), ("Bolt", crate::common::products::bolt)];
    for (name, make) in parts {
        ws.new_document();
        make(&mut ws);
        disk.save_as.push(format!("/work/parts/{name}.kpart"));
        assert!(ws.run("save"));
        disk.serve(&mut ws);
    }
    assert!(ws.run("new_product"));
    let (plate, bolt) = ("/work/parts/Plate.kpart", "/work/parts/Bolt.kpart");
    insert(&mut ws, &disk, &[plate, plate]);
    for _ in 0..3 {
        ws.click_empty();
        let group = new_in(&mut ws, "asm_new_component");
        ws.click(crate::product::view_id(group, 0), false);
        insert(&mut ws, &disk, &[plate, plate, bolt]);
        ws.click_empty();
    }
    ws.sync_products();
    ws
}

#[test]
fn the_sheets_of_a_product_are_counted_and_written() {
    let mut ws = product();
    assert!(ws.run("asm_sheet_files"), "{:?}", ws.error);
    let pieces = texts(&ws, "f_sho_pieces");
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    assert!(pieces[0].contains("Plate\t8\t"), "{pieces:?}");
    let left = texts(&ws, "f_sho_left");
    assert!(left.len() == 1 && left[0].starts_with("Bolt"), "{left:?}");
    ws.set_field(
        "f_sho_products",
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 100_000,
        },
    );
    ws.set_field_text("f_sho_name", "{name}-{thickness}mm-{count}");
    ws.set_field_text("f_sho_text", "{name}");
    ws.set_field_text("f_sho_layer_outer", "CUT");
    assert_eq!(ws.error, None);
    ws.set_field("f_sho_write", PRESS);
    let Some(FileRequest::ExportFiles { files }) = ws.take_file_request() else {
        panic!("files");
    };
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["Plate-2mm-24.dxf", "Pieces.csv"]);
    let text = String::from_utf8(files[0].1.clone()).unwrap();
    let entities = &text[text.find("ENTITIES").unwrap()..];
    // The hole is cut before the outline.
    assert!(entities.find("INNER").unwrap() < entities.find("CUT").unwrap());
    let read = crate::export::dxf_import::read(&files[0].1).unwrap();
    let is = |f: fn(&Prim) -> bool| read.strokes.iter().filter(|s| f(&s.prim)).count();
    assert_eq!(is(|p| matches!(p, Prim::Line { .. })), 4);
    assert_eq!(is(|p| matches!(p, Prim::Circle { .. })), 1);
    assert_eq!(is(|p| matches!(p, Prim::Text { .. })), 1);
    let list = String::from_utf8(files[1].1.clone()).unwrap();
    let row = list.lines().nth(1).unwrap();
    // 100 x 60 less the hole: 5685.8 mm2.
    assert!(row.contains(",24,100,60,5685.8,"), "{row}");
    assert_eq!(texts(&ws, "f_sho_result").len(), 1);
    ws.ok();
    // The next time it is known, and once it changed it is told.
    assert!(ws.run("asm_sheet_files"), "{:?}", ws.error);
    assert!(texts(&ws, "f_sho_pieces")[0].ends_with("the same"));
    ws.set_field("f_sho_changed", PRESS);
    ws.set_field("f_sho_write", PRESS);
    assert!(ws.take_file_request().is_none());
    ws.cancel();
    ws.cx.doc.state.shop.ordered[0].print = "another".into();
    assert!(ws.run("asm_sheet_files"), "{:?}", ws.error);
    assert!(texts(&ws, "f_sho_pieces")[0].ends_with("changed"));
    let kept = crate::product::to_json_at(&ws.cx.doc, None);
    let again = crate::product::read(&kept).unwrap();
    assert_eq!(again.state.shop, ws.cx.doc.state.shop);
}

#[test]
fn a_piece_left_out_is_not_written_and_a_bad_layer_is_refused() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    plate(&mut ws);
    assert!(ws.run("make_sheet_files"), "{:?}", ws.error);
    assert_eq!(texts(&ws, "f_sho_pieces").len(), 1);
    ws.set_field_text("f_sho_layer_inner", "A/B");
    assert_eq!(ws.error, Some("err_sho_layer"));
    let click = FieldValue::List {
        rows: 1,
        selected: Some(0),
    };
    ws.set_field("f_sho_pieces", click.clone());
    ws.set_field("f_sho_write", PRESS);
    assert!(ws.take_file_request().is_none());
    ws.set_field("f_sho_pieces", click);
    ws.set_field("f_sho_packed", FieldValue::Bool(true));
    ws.set_field("f_sho_write", PRESS);
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = ws.take_file_request()
    else {
        panic!("an archive");
    };
    assert_eq!(extension, "zip");
    let inside = crate::export::zip::read_stored(&bytes).unwrap();
    assert_eq!(inside.len(), 2);
}

#[test]
fn a_bracket_is_turned_over_between_its_bends() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    bracket(&mut ws);
    assert!(ws.run("make_bend_table"), "{:?}", ws.error);
    let rows = texts(&ws, "f_bent_rows");
    assert_eq!(rows.len(), 2, "{rows:?}");
    ws.set_field("f_bent_propose", PRESS);
    assert_eq!(ws.error, None);
    let said = ws.field_text("f_bent_said");
    assert!(said.starts_with("This order can be made"), "{said}");
    let rows = texts(&ws, "f_bent_rows");
    assert!(rows[1].ends_with("turn it over"), "{rows:?}");
    // While all is flat the two sides of a bend make the whole flat.
    let body = ws.cx.build.shapes[0].feature;
    let flat = ws.flat_pattern(body).unwrap().extent();
    let cells: Vec<f64> = rows[0].split('\t').filter_map(|c| c.parse().ok()).collect();
    let [.., before, behind] = cells[..] else {
        panic!("{rows:?}")
    };
    assert!((before + behind - flat.x).abs() < 0.02, "{rows:?} {flat}");
    // Moved by hand it is held against the press again.
    ws.set_field(
        "f_bent_rows",
        FieldValue::List {
            rows: 2,
            selected: Some(0),
        },
    );
    ws.set_field("f_bent_later", PRESS);
    assert!(ws.field_text("f_bent_said").starts_with("Order by hand"));
    ws.set_field("f_bent_save", PRESS);
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = ws.take_file_request()
    else {
        panic!("a table");
    };
    assert_eq!(extension, "csv");
    assert_eq!(String::from_utf8(bytes).unwrap().lines().count(), 3);
    // OK keeps the order; it is there again, and a changed bend is named.
    let chosen = texts(&ws, "f_bent_rows");
    ws.ok();
    assert_eq!(ws.cx.doc.state.shop.bends.len(), 1);
    assert!(ws.run("make_bend_table"));
    assert_eq!(texts(&ws, "f_bent_rows"), chosen);
    assert!(ws.field_text("f_bent_said").starts_with("The order kept"));
    ws.cancel();
    ws.cx.doc.state.shop.bends[0].steps[0].turn = 1.0;
    let bend = ws.cx.doc.state.shop.bends[0].steps[0].bend + 1;
    assert!(ws.run("make_bend_table"));
    let said = ws.field_text("f_bent_said");
    let named = format!("Changed since the order was kept: bend {bend}.");
    assert!(said.starts_with(&named), "{said}");
}
