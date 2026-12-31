// SPDX-License-Identifier: AGPL-3.0-or-later
//! The marking commands of Drafting (docs/design/drafting.md section 14)
//! through the workspace: a plate with two tapped holes and a plain one, drawn
//! in a front and a top view; its threads drawn, a hole table that follows a
//! new hole, a weld, a datum target, coordinates, an arrow and a flag note
//! linked to the plate's thickness that follows the part; and the bill of
//! material of a product with a sub-assembly, with its recapitulation and a
//! column of the user's own.

use crate::command::FieldValue;
use crate::common::products::{pad, rectangle, top_face};
use crate::doc::FeatureKind;
use crate::drawing::{self, Direction};
use crate::drawing_annot::{AnnotKind, TableContent, TextFrame};
use crate::naming::SubRef;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// A hole on the plate's top at `(x, y)`, tapped or not.
fn hole(ws: &mut Workspace, x: f64, y: f64, threaded: bool) {
    ws.click_empty();
    assert!(ws.run("hole"));
    let (f, face) = top_face(ws);
    ws.click_sub_at(f, SubRef::Face(face), DVec3::new(x, y, 12.0), false);
    ws.set_field("f_hole_threaded", FieldValue::Bool(threaded));
    ws.ok();
    assert_eq!(ws.error, None);
}

fn view_named(ws: &Workspace, name: &str) -> u64 {
    ws.cx
        .doc
        .drawing()
        .unwrap()
        .views()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("no view {name}"))
        .id
}

fn view(ws: &Workspace, id: u64) -> drawing::View {
    ws.cx.doc.drawing().unwrap().view(id).unwrap().1.clone()
}

/// The longest visible line of view `id`, on the sheet.
fn longest_line(ws: &Workspace, id: u64) -> (DVec2, DVec2) {
    let v = view(ws, id);
    v.cache
        .edges
        .iter()
        .filter(|e| e.visible && e.source.is_some())
        .filter_map(|e| match e.prim {
            drawing::CachedPrim::Line { a, b } => Some((
                v.to_sheet(DVec2::from_array(a)),
                v.to_sheet(DVec2::from_array(b)),
            )),
            _ => None,
        })
        .max_by(|p, q| p.0.distance(p.1).total_cmp(&q.0.distance(q.1)))
        .expect("a line")
}

fn sheet_texts(ws: &Workspace) -> Vec<String> {
    ws.drawing_sheet()
        .unwrap()
        .strokes
        .iter()
        .filter_map(|s| match &s.prim {
            kangal_kernel::draw2d::Prim::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn hole_rows(ws: &Workspace) -> Vec<crate::drawing_annot::HoleRow> {
    ws.cx
        .doc
        .drawing()
        .unwrap()
        .active()
        .tables
        .iter()
        .find_map(|t| match &t.content {
            TableContent::Holes { rows, .. } => Some(rows.clone()),
            _ => None,
        })
        .expect("a hole table")
}

/// The origin of the hole table, in its view's plane.
fn hole_origin(ws: &Workspace) -> [f64; 2] {
    ws.cx
        .doc
        .drawing()
        .unwrap()
        .active()
        .tables
        .iter()
        .find_map(|t| match &t.content {
            TableContent::Holes { origin, .. } => Some(*origin),
            _ => None,
        })
        .expect("a hole table")
}

#[test]
fn threaded_holes_hole_table_and_marks_on_a_plate_drawing() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let part = ws.active_document().unwrap();
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::new(100.0, 60.0)),
        12.0,
    );
    let plate = ws.cx.doc.state.features.last().unwrap().id;
    hole(&mut ws, 20.0, 20.0, true);
    hole(&mut ws, 80.0, 40.0, true);
    hole(&mut ws, 50.0, 30.0, false);
    assert!(ws.run("new_drawing"));
    let dwg = ws.active_document().unwrap();
    ws.ok();
    assert!(ws.run("drw_front_view"));
    ws.ok();
    let front = view_named(&ws, "Front view");
    assert!(ws.run("drw_projection_view"));
    ws.click(drawing::item(front), false);
    ws.set_field(
        "f_drw_direction",
        FieldValue::Choice {
            options: Direction::KEYS,
            selected: 2,
        },
    );
    ws.ok();
    let top = view_named(&ws, "Top view");
    // The tapped holes' threads, drawn in both views.
    for id in [front, top] {
        assert!(ws.run("drw_view_properties"));
        ws.click(drawing::item(id), false);
        ws.set_field("f_drw_threads", FieldValue::Bool(true));
        ws.set_field("f_drw_hidden_lines", FieldValue::Bool(true));
        ws.ok();
        assert!(ws.error.is_none(), "{:?}", ws.error);
    }
    let threads = |ws: &Workspace, id| {
        view(ws, id)
            .cache
            .threads
            .iter()
            .filter(|e| e.source.is_some_and(|[s, _]| s == drawing::THREAD_SOURCE))
            .count()
    };
    assert!(threads(&ws, top) >= 2, "a thin arc per tapped hole");
    assert!(threads(&ws, front) >= 4, "two thin lines per tapped hole");
    // The hole table of the top view; the view taken by a click.
    assert!(ws.run("drw_hole_table"));
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_hole_view"), "an empty box says so");
    ws.error = None;
    ws.click(drawing::item(top), false);
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let rows = hole_rows(&ws);
    assert_eq!(rows.len(), 3, "{rows:?}");
    // Positions from the view's origin: the model's origin, not the middle
    // of the view (the view origin).
    let origin = hole_origin(&ws);
    let mut xs: Vec<f64> = rows
        .iter()
        .map(|r| (r.center[0] - origin[0]).abs())
        .collect();
    xs.sort_by(f64::total_cmp);
    for (x, want) in xs.iter().zip([20.0, 50.0, 80.0]) {
        assert!((x - want).abs() < 1e-6, "{xs:?}");
    }
    assert!(rows.iter().all(|r| r.diameter > 1.0));
    let texts = sheet_texts(&ws);
    for t in ["Hole", "Diameter", "A1"] {
        assert!(texts.iter().any(|x| x == t), "{t} on the sheet");
    }
    let label = &rows[0].label;
    assert_eq!(
        texts.iter().filter(|t| *t == label).count(),
        2,
        "in the table and beside its hole"
    );
    // Marks on the front view's longest line.
    let (a, b) = longest_line(&ws, front);
    let mid = (a + b) / 2.0;
    let place = mid + DVec2::new(20.0, 25.0);
    assert!(ws.run("drw_weld"));
    ws.set_field_text("f_drw_weld_tail", "111");
    ws.set_field("f_drw_weld_all_around", FieldValue::Bool(true));
    assert!(ws.drawing_point(mid));
    assert!(ws.drawing_point(place));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    assert!(ws.run("drw_datum_target"));
    ws.set_field_text("f_drw_datum_target_label", "b2");
    ws.set_field("f_drw_datum_target_diameter", FieldValue::Length(6.0));
    assert!(ws.drawing_point(a + (b - a) * 0.25));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert!(ws.run("drw_coord_dim"));
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_coord_target"));
    ws.error = None;
    assert!(ws.drawing_point(a));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert!(ws.run("drw_flag_note"));
    ws.set_field_text("f_drw_text", "T=<Pad.1\\FirstLimit>");
    assert!(ws.drawing_point(a + (b - a) * 0.75));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert!(ws.run("drw_arrow"));
    assert!(ws.drawing_point(DVec2::new(40.0, 60.0)));
    assert!(ws.drawing_point(DVec2::new(70.0, 80.0)));
    assert!(ws.active_id().is_none());
    let notes = view(&ws, front).annotations;
    assert!(notes.iter().any(|n| matches!(
        &n.kind,
        AnnotKind::Weld { tail, all_around: true, .. } if tail == "111"
    )));
    assert!(notes.iter().any(|n| matches!(
        &n.kind,
        AnnotKind::DatumTarget { label, radius, .. } if label == "B2" && *radius == 3.0
    )));
    assert!(notes
        .iter()
        .any(|n| matches!(n.kind, AnnotKind::Coordinate { .. })));
    assert!(notes.iter().any(|n| matches!(
        &n.kind,
        AnnotKind::Text { frame: TextFrame::Flag, links, .. } if links.get("Pad.1\\FirstLimit").map(String::as_str) == Some("12")
    )));
    assert!(ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .active()
        .annotations
        .iter()
        .any(|n| matches!(n.kind, AnnotKind::Arrow { .. })));
    let texts = sheet_texts(&ws);
    for t in ["111", "B2", "T=12"] {
        assert!(texts.iter().any(|x| x == t), "{t} on the sheet: {texts:?}");
    }
    assert!(texts.iter().any(|t| t.starts_with('(') && t.contains(", ")));
    // The part changes: thicker, a fourth hole. Update follows both.
    ws.activate_document(part);
    ws.cx.doc.checkpoint();
    if let Some(FeatureKind::Pad(p)) = ws.cx.doc.feature_mut(plate).map(|f| &mut f.kind) {
        p.first.length = 15.0;
    }
    ws.refresh();
    hole(&mut ws, 80.0, 15.0, false);
    ws.activate_document(dwg);
    ws.sync_products();
    assert!(ws.run("update"));
    assert_eq!(hole_rows(&ws).len(), 4);
    assert!(sheet_texts(&ws).iter().any(|t| t == "T=15"));
    // Saved and read back the same; one Undo takes the Update back.
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(back.drawing(), ws.cx.doc.drawing());
}

#[test]
fn bill_of_material_recapitulation_and_user_columns_of_a_product() {
    use crate::common::products::{insert, new_in, saved_parts, Disk};
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    insert(
        &mut ws,
        &disk,
        &["/work/parts/Bracket.kpart", "/work/parts/Bolt.kpart"],
    );
    // A sub-assembly of the product's own with two more bolts.
    ws.click_empty();
    let sub = new_in(&mut ws, "asm_new_component");
    ws.click(crate::product::view_id(sub, 0), false);
    insert(
        &mut ws,
        &disk,
        &["/work/parts/Bolt.kpart", "/work/parts/Bolt.kpart"],
    );
    assert_eq!(ws.components(top).len(), 5);
    ws.sync_products();
    assert!(ws.run("new_drawing"));
    ws.ok();
    assert!(ws.run("drw_front_view"));
    let rows = ws.list_rows("f_drw_source");
    let k = rows
        .iter()
        .position(|r| ws.list_row_text(r).contains("Product1"))
        .expect("the product is listed");
    ws.set_field(
        "f_drw_source",
        FieldValue::List {
            rows: rows.len(),
            selected: Some(k),
        },
    );
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    // The bill with its recapitulation.
    assert!(ws.run("drw_bom"));
    ws.set_field("f_drw_bom_recap", FieldValue::Bool(true));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let table = |ws: &Workspace| ws.cx.doc.drawing().unwrap().active().tables[0].clone();
    let t = table(&ws);
    let TableContent::Bom { rows, recap, .. } = &t.content else {
        panic!("{:?}", t.content);
    };
    assert_eq!(
        rows.len(),
        3,
        "bracket, bolt and the sub-assembly: {rows:?}"
    );
    let short: Vec<(&str, usize)> = (recap.iter().flatten())
        .map(|r| (r.part_number.as_str(), r.quantity))
        .collect();
    assert_eq!(short, [("Bracket", 1), ("Bolt", 3)]);
    let texts = sheet_texts(&ws);
    assert!(texts.iter().any(|t| t == "Total Quantity"));
    assert!(texts.iter().any(|t| t == "3"));
    // Table Properties: a Material column, the bracket's steel.
    assert!(ws.run("drw_table_properties"));
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_no_bom"));
    ws.error = None;
    let (lo, hi) = t.rect(&Default::default());
    assert!(ws.drawing_point((lo + hi) / 2.0));
    assert_eq!(ws.field_text("f_drw_bom_columns"), "");
    ws.set_field_text("f_drw_bom_columns", "Material, Supplier");
    ws.set_field_text("f_drw_bom_cells", "Bracket | S235 | Acme\nBolt | 8.8");
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let texts = sheet_texts(&ws);
    for t in ["Material", "Supplier", "S235", "Acme", "8.8"] {
        assert!(texts.iter().any(|x| x == t), "{t} in the bill");
    }
    // One undo takes the columns back; the file keeps them.
    let saved = crate::doc::Document::read(&ws.document_text()).unwrap();
    let TableContent::Bom { columns, cells, .. } =
        &saved.drawing().unwrap().active().tables[0].content
    else {
        panic!();
    };
    assert_eq!(columns, &["Material", "Supplier"]);
    assert_eq!(cells["Bolt"], ["8.8"]);
    assert!(ws.run("undo"));
    let TableContent::Bom { columns, .. } = &table(&ws).content else {
        panic!();
    };
    assert!(columns.is_empty());
}
