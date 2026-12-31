// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of bodies and boolean features: Insert Body from the ribbon, the
//! Add dialog filled from the tree, Define In Work Object from the tree's
//! context menu.

use super::shaft_tests::profile_sketch;
use super::tests::{harness, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, Pick};
use kangal_core::doc::FeatureId;

fn id_of(h: &Harness<'static, App>, name: &str) -> FeatureId {
    let s = &h.state().session;
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

/// A padded rectangle in the in-work body.
fn pad(h: &mut Harness<'static, App>, r: [f64; 4], length: f64) {
    let s = &mut h.state_mut().session;
    profile_sketch(s, r, false);
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    s.click_empty();
}

#[test]
fn insert_body_from_the_ribbon_underlines_the_new_body_in_the_tree() {
    let mut h = harness();
    pad(&mut h, [0.0, 0.0, 40.0, 20.0], 10.0);
    h.run_steps(30);
    press(&mut h, "Body");
    h.run_steps(3);
    h.get_by_label("Body.2");
    let body2 = id_of(&h, "Body.2");
    let s = &h.state().session;
    assert_eq!(s.cx.doc.in_work_body(), Some(body2));
    assert!(
        s.cx.underlined(body2),
        "the tree underlines the in-work body"
    );
    let part = s.cx.doc.main_body().unwrap();
    assert!(!s.cx.underlined(part));
    // A pad now goes into Body.2: two solids.
    pad(&mut h, [50.0, 0.0, 60.0, 10.0], 5.0);
    h.run_steps(3);
    assert_eq!(h.state().session.visible().solids.len(), 2);
    // Back to PartBody from the tree's context menu.
    h.get_by_label("PartBody").click_secondary();
    h.run_steps(3);
    press(&mut h, "Define In Work Object");
    let s = &h.state().session;
    assert_eq!(s.cx.doc.in_work_body(), Some(part));
    assert!(s.cx.underlined(part) && !s.cx.underlined(body2));
}

#[test]
fn add_from_the_ribbon_takes_the_bodies_clicked_in_the_tree() {
    let mut h = harness();
    pad(&mut h, [0.0, 0.0, 40.0, 20.0], 10.0);
    h.state_mut().session.run("insert_body");
    pad(&mut h, [20.0, 5.0, 60.0, 15.0], 10.0);
    let (part, body2) = (
        h.state().session.cx.doc.main_body().unwrap(),
        id_of(&h, "Body.2"),
    );
    h.run_steps(30);
    press(&mut h, "Add");
    h.get_by_label("To");
    // The operated body from the tree; the target becomes PartBody.
    h.query_all_by_label("Body.2")
        .next()
        .expect("the tree shows Body.2")
        .click();
    h.run_steps(3);
    let rows = h.state().session.dialog().unwrap();
    let value = |key: &str| rows.iter().find(|f| f.key == key).unwrap().value;
    assert!(matches!(
        value("f_bool_add"),
        FieldValue::Slot { filled: Some(Pick::Feature(b)), .. } if b == body2
    ));
    assert!(matches!(
        value("f_bool_to"),
        FieldValue::Slot { filled: Some(Pick::Feature(b)), .. } if b == part
    ));
    press(&mut h, "OK");
    h.run_steps(3);
    h.get_by_label("Add.1");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    assert_eq!(s.cx.build.shapes.len(), 1, "Body.2 is drawn in PartBody");
    // 8000 + 4000 - 20 x 10 x 10 in common.
    let volume = s.cx.build.shapes[0].mesh.volume();
    assert!((volume - 10000.0).abs() < 1e-6, "{volume}");
    // The tree: Body.2 one level under Add.1.
    let tree = s.cx.doc.tree();
    let depth = |id| tree.iter().find(|r| r.0 == id).unwrap().1;
    assert_eq!(depth(body2), depth(id_of(&h, "Add.1")) + 1);
}
