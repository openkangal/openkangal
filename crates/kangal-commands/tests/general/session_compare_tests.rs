// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two shapes over each other (docs/design/shape-compare.md): open documents,
//! two iterations of the vault, a part and a product.

use crate::command::FieldValue;
use crate::common::products::{bolt, bracket, move_to, near, pad, product_of, rectangle};
use crate::shape_compare::{BOTH, NEWER, OLDER};
use crate::vault_tests::{dialog, pick, product_in_a_vault, texts, Fx};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// A plate `height` high.
fn plate(ws: &mut Workspace, height: f64) {
    ws.new_document();
    let corners = rectangle(DVec2::ZERO, DVec2::new(20.0, 20.0));
    pad(ws, false, corners, height);
}

fn colours(ws: &Workspace) -> Vec<[u8; 3]> {
    let looks = ws.visible().solid_looks;
    looks.iter().filter_map(|l| l[0].color).collect()
}

#[test]
fn two_open_parts_lie_over_each_other() {
    let mut ws = Workspace::empty();
    plate(&mut ws, 10.0);
    plate(&mut ws, 12.0);
    let own = ws.visible().solids.len();
    assert!(ws.run("compare_shapes"));
    // The document in front is the newer one, the other the older.
    ws.set_field("f_shc_compare", FieldValue::Button { enabled: true });
    assert!(ws.take_file_request().is_none());
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let state = ws.field_text("f_shc_state");
    assert!(state.starts_with("1 of 1 bodies differ"), "{state}");
    let rows = texts(&ws, "f_shc_bodies");
    let cells: Vec<&str> = rows[1].split('\t').collect();
    assert_eq!(cells[1], "Changed", "{rows:?}");
    assert_eq!(cells[3..], ["0 mm\u{b3}", "800 mm\u{b3}", "-"], "{rows:?}");
    assert_eq!(colours(&ws), [BOTH, NEWER]);
    // Nothing of it can be picked.
    assert!(ws.visible().planes.is_empty());
    // At the older end the newer one's own material is gone.
    ws.set_field(
        "f_shc_blend",
        FieldValue::Slider {
            value: 0.0,
            min: 0.0,
            max: 100.0,
            unit: crate::command::Unit::Of(crate::units::Quantity::Real),
        },
    );
    assert_eq!(colours(&ws), [BOTH]);
    // Another pair: what was found goes, and the document is seen again.
    ws.set_field(
        "f_shc_older",
        FieldValue::List {
            rows: 2,
            selected: Some(1),
        },
    );
    assert!(ws.scene().is_none());
    ws.ok();
    assert_eq!(ws.visible().solids.len(), own);
}

#[test]
fn a_part_and_a_product_are_no_pair() {
    let mut ws = Workspace::empty();
    plate(&mut ws, 10.0);
    assert!(ws.run("new_product"));
    assert!(ws.enabled("compare_shapes"));
    assert!(ws.run("compare_shapes"));
    let row = |k| FieldValue::List {
        rows: 2,
        selected: Some(k),
    };
    ws.set_field("f_shc_older", row(0));
    ws.set_field("f_shc_newer", row(1));
    let fields = ws.dialog().unwrap();
    let button = fields.iter().find(|f| f.key == "f_shc_compare").unwrap();
    assert_eq!(button.value, FieldValue::Button { enabled: false });
}

#[test]
fn a_moved_component_of_a_product_is_found_against_the_vault() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    dialog(&mut ws, &mut disk, "vault_check_out", |ws| {
        pick(ws, "f_vd_items", "Product1")
    });
    let product = ws.active_document().unwrap();
    let bolt = ws.components(product)[2].id;
    let before = ws.assembly.origins.iter().find(|o| o.path == [bolt]);
    let to = before.unwrap().at.translation + DVec3::new(0.0, 0.0, 50.0);
    move_to(&mut ws, bolt, to);
    disk.serve(&mut ws);
    assert!(ws.run("vault_compare"));
    pick(&mut ws, "f_vd_items", "Product1");
    disk.serve(&mut ws);
    pick(&mut ws, "f_vd_from", "A.1");
    ws.set_field("f_vd_compare", FieldValue::Button { enabled: true });
    disk.serve(&mut ws);
    let state = ws.field_text("f_shc_state");
    assert!(state.contains("Product1 A.1 to Product1 (open)"), "{state}");
    let rows = texts(&ws, "f_shc_bodies");
    assert_eq!(rows.len(), 4, "all, and three parts: {rows:?}");
    let cells: Vec<&str> = rows[1].split('\t').collect();
    assert!(cells[0].starts_with("Bolt"), "{rows:?}");
    assert_eq!((cells[1], cells[5]), ("Moved", "50 mm"), "{rows:?}");
    assert!(rows[2..].iter().all(|r| r.contains("\tSame\t")), "{rows:?}");
    // The open documents are as they were.
    ws.cancel();
    let now = ws.assembly.origins.iter().find(|o| o.path == [bolt]);
    near(now.unwrap().at.translation, to);
}

#[test]
fn two_iterations_of_a_part_are_compared_the_older_first() {
    let Fx {
        mut ws, mut disk, ..
    } = product_in_a_vault();
    dialog(&mut ws, &mut disk, "vault_check_out", |ws| {
        pick(ws, "f_vd_items", "Bolt")
    });
    let bolt = ws.find("Bolt").expect("checked out and open");
    assert!(ws.activate_document(bolt));
    let corners = rectangle(DVec2::splat(-20.0), DVec2::splat(20.0));
    pad(&mut ws, false, corners, 5.0);
    dialog(&mut ws, &mut disk, "vault_check_in", |_| ());
    assert!(ws.run("vault_compare"));
    pick(&mut ws, "f_vd_items", "Bolt");
    disk.serve(&mut ws);
    // Chosen the wrong way round.
    pick(&mut ws, "f_vd_from", "A.2");
    pick(&mut ws, "f_vd_to", "A.1");
    ws.set_field("f_vd_compare", FieldValue::Button { enabled: true });
    disk.serve(&mut ws);
    let state = ws.field_text("f_shc_state");
    assert!(state.contains("Bolt A.1 to Bolt A.2"), "{state}");
    assert!(colours(&ws).contains(&NEWER));
    assert!(!colours(&ws).contains(&OLDER));
    let changes = texts(&ws, "f_vd_changes");
    assert!(changes.iter().any(|c| c.contains("Added")), "{changes:?}");
}

#[test]
fn two_open_products_show_what_was_added() {
    let parts: [(&str, fn(&mut crate::session::Session)); 2] =
        [("Bracket", bracket), ("Bolt", bolt)];
    let files = ["/work/parts/Bracket.kpart", "/work/parts/Bolt.kpart"];
    let at = [DVec3::ZERO, DVec3::new(0.0, 0.0, 40.0)];
    let (mut ws, _) = product_of(&parts, &files, &at);
    // Its own text opened again, without the bolt.
    let mut file: serde_json::Value = serde_json::from_str(&ws.document_text()).unwrap();
    let list = file["document"]["components"].as_array_mut().unwrap();
    list.truncate(1);
    file["id"] = "00000000-0000-4000-8000-000000000001".into();
    assert!(ws.opened(&file.to_string(), Some("/work/Less.kproduct".into())));
    ws.sync_products();
    assert!(ws.run("compare_shapes"));
    ws.set_field("f_shc_compare", FieldValue::Button { enabled: true });
    let _ = ws.take_file_request();
    let rows = texts(&ws, "f_shc_bodies");
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(rows[1].contains("\tMissing\t"), "{rows:?}");
    assert!(rows[2].contains("\tSame\t"), "{rows:?}");
}
