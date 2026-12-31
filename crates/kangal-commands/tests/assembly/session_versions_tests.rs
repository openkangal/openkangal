// SPDX-License-Identifier: AGPL-3.0-or-later
//! Versions of a product and sizes of a component
//! (docs/design/product-versions.md), on a vice of plain blocks: a body, a
//! jaw, two bars whose part has two lengths in its table, and a cover.

use super::asm_values_and_numbering_tests::product;
use super::constraint_tests::bounds;
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::product::{view_id, ComponentId, Placement};
use crate::session::Session;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};

const PRESS: FieldValue = FieldValue::Button { enabled: true };

fn block(s: &mut Session, x: f64, y: f64, z: f64) {
    pad(s, false, rectangle(DVec2::ZERO, DVec2::new(x, y)), z);
}

fn body(s: &mut Session) {
    block(s, 200.0, 80.0, 60.0);
}

fn jaw(s: &mut Session) {
    block(s, 40.0, 80.0, 50.0);
}

fn cover(s: &mut Session) {
    block(s, 200.0, 80.0, 2.0);
}

/// 20 x 20, as long as the row of its table says: S 150, L 250.
fn bar(s: &mut Session) {
    block(s, 20.0, 20.0, 150.0);
    let rows = s.cx.doc.param_rows();
    let length = rows.iter().find(|r| !r.user && r.value == 150.0);
    let length = length.expect("the length of the pad").target.clone();
    let doc = &mut s.cx.doc;
    let table = doc.design_table_of(&[length]).unwrap();
    let head = doc.design_table(table).unwrap().columns[0].clone();
    let line = |name: &str, l: &str| vec![name.to_owned(), l.to_owned()];
    let rows = vec![line("S", "150"), line("L", "250")];
    doc.set_table_cells(table, vec!["Name".into(), head], rows)
        .unwrap();
    s.refresh();
}

/// The vice with its cover off.
fn vice() -> (Workspace, DocumentId, Vec<ComponentId>) {
    let parts: &[(&str, fn(&mut Session))] =
        &[("V-1", body), ("V-2", jaw), ("V-3", bar), ("V-4", cover)];
    let (mut ws, p, ids) = product(parts, &["V-1", "V-2", "V-3", "V-3", "V-4"]);
    let edited = ws.cx.doc.product_mut().unwrap();
    edited.component_mut(ids[4]).unwrap().off = true;
    ws.sync_products();
    (ws, p, ids)
}

/// Steel of what is shown, kg.
fn steel(ws: &Workspace) -> f64 {
    let shapes = ws.cx.build.shapes.iter();
    7.85e-6 * shapes.map(|s| s.mesh.volume()).sum::<f64>()
}

fn length(ws: &Workspace, c: ComponentId) -> f64 {
    let (lo, hi) = bounds(ws, c);
    hi.z - lo.z
}

fn listed(ws: &mut Workspace) -> Vec<String> {
    ws.click_empty();
    assert!(ws.run("asm_bill"));
    ws.sync_products();
    let rows = ws.list_rows("f_bom_rows");
    let texts = rows.iter().map(|r| ws.list_row_text(r)).collect();
    ws.cancel();
    texts
}

fn choose_size(ws: &mut Workspace, c: ComponentId, row: usize) {
    ws.click_empty();
    ws.click(view_id(c, 0), false);
    assert!(ws.run("asm_component_size"));
    ws.set_field(
        "f_size_rows",
        FieldValue::List {
            rows: 0,
            selected: Some(row),
        },
    );
    ws.ok();
    assert_eq!(ws.error, None);
    ws.sync_products();
}

fn typed(ws: &mut Workspace, cell: &str, text: &str) {
    ws.set_field_text(&format!("f_ver_table[{cell}]"), text);
    assert_eq!(ws.error, None, "{cell}");
    ws.sync_products();
}

fn show(ws: &mut Workspace, row: usize) {
    ws.click_empty();
    assert!(ws.run("asm_versions"));
    let table = FieldValue::Table {
        rows: 0,
        selected: Some(row),
    };
    ws.set_field("f_ver_table", table);
    ws.set_field("f_ver_use", PRESS);
    assert_eq!(ws.error, None);
    ws.ok();
    ws.sync_products();
}

#[test]
fn two_sizes_of_one_part_stand_side_by_side() {
    let (mut ws, _, ids) = vice();
    assert_eq!(length(&ws, ids[2]), 150.0);
    choose_size(&mut ws, ids[2], 2);
    assert!((length(&ws, ids[2]) - 250.0).abs() < 1e-9);
    assert!((length(&ws, ids[3]) - 150.0).abs() < 1e-9, "the other one");
    let rows = listed(&mut ws);
    assert!(rows.iter().any(|r| r.contains("V-3-L")), "{rows:?}");
    assert_eq!(rows.len(), 4, "{rows:?}");
    // One step back.
    assert!(ws.run("undo"));
    ws.sync_products();
    assert!((length(&ws, ids[2]) - 150.0).abs() < 1e-9);
}

#[test]
fn three_versions_have_three_masses_and_three_lists() {
    let (mut ws, _, ids) = vice();
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9 * b;
    assert!(near(steel(&ws), 9.734), "{}", steel(&ws));
    ws.click_empty();
    assert!(ws.run("asm_versions"));
    ws.set_field("f_ver_new", PRESS);
    typed(&mut ws, "#0, #0", "Closed");
    typed(&mut ws, "#1, #0", "Long");
    // Whether the cover is there, and the size of the first bar.
    ws.click(view_id(ids[2], 0), false);
    ws.set_field("f_ver_add_size", PRESS);
    assert_eq!(ws.error, None);
    ws.sync_products();
    ws.set_field(
        "f_ver_component",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    // The cover is not in the view: its column comes with a pasted table.
    let cover = ws.cx.doc.product().unwrap().component(ids[4]).unwrap();
    let head = format!("Version;{}\nClosed;no\nLong;yes\n", cover.instance);
    ws.set_field_text("f_ver_table", &head);
    assert_eq!(ws.error, None);
    typed(&mut ws, "#1, #4", "L");
    assert!(near(steel(&ws), 9.734), "Closed is shown still");
    ws.ok();

    show(&mut ws, 1);
    assert!(near(steel(&ws), 10.2992), "{}", steel(&ws));
    let long = listed(&mut ws);
    assert_eq!(long.len(), 5, "{long:?}");
    // The jaw is moved here; the other version keeps where it had it.
    let jaw = |ws: &mut Workspace| {
        let p = ws.cx.doc.product_mut().unwrap();
        p.component_mut(ids[1]).unwrap().placement
    };
    let closed_at = jaw(&mut ws);
    let open_at = Placement::translation(DVec3::new(70.0, 0.0, 0.1));
    let p = ws.cx.doc.product_mut().unwrap();
    p.component_mut(ids[1]).unwrap().placement = open_at;
    show(&mut ws, 0);
    assert!(near(steel(&ws), 9.734));
    assert_eq!(jaw(&mut ws), closed_at);
    assert_eq!(listed(&mut ws).len(), 3);
    show(&mut ws, 1);
    assert_eq!(jaw(&mut ws), open_at);
    assert_eq!(listed(&mut ws), long);
}

#[test]
fn a_size_follows_its_row_and_says_when_it_is_gone() {
    let (mut ws, p, ids) = vice();
    choose_size(&mut ws, ids[2], 2);
    let part = ws.cx.doc.product().unwrap().component(ids[2]).unwrap();
    let part = part.document().unwrap().to_owned();
    let part = ws.find_permanent(&part).unwrap();
    let edit = |ws: &mut Workspace, rows: &[(&str, &str)]| {
        assert!(ws.activate_document(part));
        let doc = &mut ws.cx.doc;
        let t = doc.state.parameters.tables[0].clone();
        let line = |r: &(&str, &str)| vec![r.0.to_owned(), r.1.to_owned()];
        let rows = rows.iter().map(line).collect();
        doc.set_table_cells(t.id, t.columns, rows).unwrap();
        ws.refresh();
        assert!(ws.activate_document(p));
        ws.sync_products();
    };
    edit(&mut ws, &[("L", "260"), ("S", "150")]);
    assert!((length(&ws, ids[2]) - 260.0).abs() < 1e-9, "its row moved");
    edit(&mut ws, &[("S", "150")]);
    let shown = |c: ComponentId| {
        let of = |s: &crate::build::Shape| crate::product::component_of(s.feature) == c;
        ws.cx.build.shapes.iter().any(of)
    };
    assert!(!shown(ids[2]), "no other row is taken for it");
    assert!(shown(ids[3]));
}
