// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screenshots of a product's tree with the names standard parts really
//! have (docs/design/product-tree.md): grouped, folded, cut, filtered.

use super::backgrounds::on_background;
use super::engineering::{click, face, ok, round};
use super::standard_parts::{cover, plates_with};
use super::*;
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::options::Background;
use kangal_core::product_lines::keys;
use kangal_core::DVec2;
use serde_json::json;

/// Two plates held by a screw, two washers and a nut in each corner.
fn bolted_plates() -> Harness<'static, App> {
    let v = DVec2::new;
    let mut h = plates_with(&[v(10.0, 10.0), v(50.0, 10.0), v(50.0, 30.0), v(10.0, 30.0)]);
    let hole = face(&h.state().session, cover(&h), round(4.5));
    let s = &mut h.state_mut().session;
    for key in ["f_stdp_washer", "f_stdp_nut"] {
        s.set_field(key, FieldValue::Bool(true));
    }
    click(&mut h, hole);
    let s = &mut h.state_mut().session;
    s.set_field("f_stdp_alike", FieldValue::Bool(true));
    ok(&mut h);
    let s = &mut h.state_mut().session;
    s.sync_products();
    s.click_empty();
    let product = s.active_document().expect("a product");
    assert_eq!(s.components(product).len(), 2 + 4 * 4);
    s.run("view_iso");
    s.run("fit_all");
    h.run_steps(5);
    h
}

fn set(h: &mut Harness<'static, App>, key: &str, value: serde_json::Value) {
    assert!(h.state_mut().session.interface_mut().set(key, &value));
    h.run_steps(3);
}

/// Instances named otherwise: the whole designation in every one.
fn with_long_names(h: &mut Harness<'static, App>) {
    let s = &mut h.state_mut().session;
    let rows = s.product_tree();
    let product = s.cx.doc.product_mut().unwrap();
    let mut n = 0;
    for row in rows {
        let (Some(c), Some(names)) = (row.component, row.names) else {
            continue;
        };
        if names.standard {
            n += 1;
            let name = format!("{}.{n}", names.part_number);
            product.component_mut(c).unwrap().instance = name;
        }
    }
    h.run_steps(3);
}

#[test]
fn standard_parts_in_a_group_opened_and_cut() {
    let _gpu = gpu();
    let mut h = bolted_plates();
    snap(&mut h, "product_tree_group");
    press(&mut h, "Standard parts (16)");
    snap(&mut h, "product_tree_folds");
    // The selected screw under its closed line.
    let rows = h.state().session.product_tree();
    let screw = rows.iter().find(|r| r.text.contains("(M8x")).unwrap();
    let screw = screw.component.unwrap();
    let id = kangal_core::product::view_id(screw, 0);
    h.state_mut().session.click(id, false);
    snap(&mut h, "product_tree_selected");
}

#[test]
fn every_row_with_long_names_dark_and_light() {
    let _gpu = gpu();
    let mut h = bolted_plates();
    with_long_names(&mut h);
    set(&mut h, "tree_groups", json!(false));
    set(&mut h, "tree_fold", json!(false));
    snap(&mut h, "product_tree_old_names");
    set(&mut h, "tree_width", json!(180));
    set(&mut h, "theme", json!("light"));
    on_background(&mut h, Background::Light);
    snap(&mut h, "product_tree_narrow_light");
}

#[test]
fn filtered_in_a_panel() {
    let _gpu = gpu();
    let mut h = bolted_plates();
    set(&mut h, "tree_place", json!("right"));
    let interface = h.state_mut().session.interface_mut();
    interface.set_tree_filter(Some("M8x35".to_owned()));
    h.run_steps(3);
    snap(&mut h, "product_tree_filtered");
}

/// Hidden, not found and fixed ones in closed lines.
#[test]
fn a_closed_line_with_marks() {
    let _gpu = gpu();
    let mut h = bolted_plates();
    let rows = h.state().session.product_tree();
    let standard = rows
        .iter()
        .filter(|r| r.names.as_ref().is_some_and(|n| n.standard));
    let first = standard.filter_map(|r| r.component).next().unwrap();
    h.state_mut().session.hide_show_components(&[first]);
    let constraints = rows.iter().filter_map(keys::of_row).last().unwrap();
    let shut = FeatureId(keys::closed(constraints));
    h.state_mut().collapsed.insert(Some(shut));
    press(&mut h, "Standard parts (16)");
    snap(&mut h, "product_tree_marks");
}
