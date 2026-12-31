// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bill of material of a drawing and its balloons show the numbers the
//! product holds, and only what its lists count (docs/design/
//! component-state.md, "Lists").

use super::drawing_tests::{notes_of, sheet_texts, view_id};
use crate::command::FieldValue;
use crate::common::products::{insert, saved_parts, Disk};
use crate::drawing_annot::{AnnotKind, TableContent};
use crate::product::{Numbering, Placement};
use crate::workspace::{DocumentId, Workspace};

/// A bracket and two bolts numbered from P-101, with a front view, a bill of
/// material and balloons.
fn drawn() -> (Workspace, DocumentId, DocumentId, u64) {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    let files = [
        "/work/parts/Bracket.kpart",
        "/work/parts/Bolt.kpart",
        "/work/parts/Bolt.kpart",
    ];
    insert(&mut ws, &disk, &files);
    // The bolts stand on the bracket's plate, where the view shows them.
    let ids: Vec<_> = ws.components(p).iter().map(|c| c.id).collect();
    let product = ws.cx.doc.product_mut().unwrap();
    for (c, x) in [(ids[1], 25.0), (ids[2], 45.0)] {
        let at = Placement::translation(glam::DVec3::new(x, 20.0, 8.0));
        product.component_mut(c).unwrap().placement = at;
    }
    number(&mut ws);
    assert!(ws.run("new_drawing"));
    let drawing = ws.active_document().unwrap();
    ws.ok();
    assert!(ws.run("drw_front_view"));
    let rows = ws.list_rows("f_drw_source");
    let mut names = rows.iter().map(|r| ws.list_row_text(r));
    let k = names.position(|n| n.contains("Product1")).unwrap();
    let source = FieldValue::List {
        rows: rows.len(),
        selected: Some(k),
    };
    drop(names);
    ws.set_field("f_drw_source", source);
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    for id in ["drw_bom", "drw_generate_balloons"] {
        assert!(ws.run(id));
        ws.ok();
        assert!(ws.error.is_none(), "{id}: {:?}", ws.error);
    }
    let front = view_id(&ws, "Front view");
    (ws, p, drawing, front)
}

/// Generate Numbering on the active product: P-101, P-102, ...
fn number(ws: &mut Workspace) {
    let how = Numbering {
        first: 101,
        prefix: "P-".into(),
        ..Numbering::default()
    };
    let p = ws.cx.doc.product_mut().unwrap();
    p.generate_numbers(None, &how);
    ws.sync_products();
}

/// Number, part number and quantity of each row of the bill.
fn rows(ws: &Workspace) -> Vec<(String, String, usize)> {
    let d = ws.cx.doc.drawing().unwrap();
    let TableContent::Bom { rows, .. } = &d.active().tables[0].content else {
        panic!("no bill of material");
    };
    let labels = crate::drawing_bom::labels(rows);
    let of = labels.into_iter().zip(rows);
    of.map(|(label, r)| (label, r.part_number.clone(), r.quantity))
        .collect()
}

fn balloons(ws: &Workspace, view: u64) -> Vec<String> {
    let notes = notes_of(ws, view);
    let texts = notes.iter().filter_map(|n| match &n.kind {
        AnnotKind::Balloon { text, .. } => Some(text.clone()),
        _ => None,
    });
    let mut out: Vec<String> = texts.collect();
    out.sort();
    out
}

fn row(label: &str, name: &str, quantity: usize) -> (String, String, usize) {
    (label.into(), name.into(), quantity)
}

#[test]
fn the_bill_and_the_balloons_follow_the_numbers_of_the_product() {
    let (mut ws, p, drawing, front) = drawn();
    let first = [row("P-101", "Bracket", 1), row("P-102", "Bolt", 2)];
    assert_eq!(rows(&ws), first);
    assert_eq!(balloons(&ws, front), ["P-101", "P-102"]);

    // One bolt is not listed; the parts are numbered again from 10.
    ws.activate_document(p);
    let bolt = ws.components(p)[2].id;
    let product = ws.cx.doc.product_mut().unwrap();
    product.component_mut(bolt).unwrap().not_listed = true;
    let anew = Numbering {
        first: 10,
        step: 10,
        keep: false,
        ..Numbering::default()
    };
    product.generate_numbers(None, &anew);
    ws.sync_products();
    ws.activate_document(drawing);
    ws.sync_products();
    // Nothing on the sheet changes by itself.
    assert_eq!(rows(&ws), first);
    assert!(ws.drawing_out_of_date());
    assert!(ws.run("update"));
    assert_eq!(rows(&ws), [row("10", "Bracket", 1), row("20", "Bolt", 1)]);
    assert_eq!(balloons(&ws, front), ["10", "20"]);
    assert!(!ws.drawing_out_of_date());
}

#[test]
fn the_columns_and_the_order_of_a_bill_are_chosen() {
    let (mut ws, _, _, _) = drawn();
    let table = ws.cx.doc.drawing().unwrap().active().tables[0].clone();
    let (lo, hi) = table.rect(&Default::default());
    assert!(ws.run("drw_table_properties"));
    assert!(ws.drawing_point((lo + hi) / 2.0));
    ws.set_field_text("f_drw_bom_shown", "Number = Item, Part Number, Material");
    let by_part = FieldValue::Choice {
        options: &[],
        selected: 2,
    };
    ws.set_field("f_drw_bom_order", by_part);
    ws.set_field("f_drw_bom_down", FieldValue::Bool(true));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let table = ws.cx.doc.drawing().unwrap().active().tables[0].clone();
    let shown = table.table(None).rows;
    assert_eq!(shown[0], ["Item", "Part Number", "Material"]);
    let parts: Vec<&str> = shown[1..].iter().map(|r| r[1].as_str()).collect();
    assert_eq!(parts, ["Bolt", "Bracket"]);
    assert!(
        table.rect(&Default::default()).0.y < table.at[1],
        "it goes down"
    );
    assert!(sheet_texts(&ws).iter().any(|t| t == "Item"));
}
