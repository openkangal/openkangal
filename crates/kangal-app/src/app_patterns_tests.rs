// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of Mirror and the patterns: Mirror and the Patterns family on the
//! ribbon, the dialog's boxes filled from the tree, a feature selected first
//! as the object, an instance removed with the dialog's button.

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

fn row(h: &Harness<'static, App>, key: &str) -> FieldValue {
    h.state()
        .session
        .dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

/// The exact volume of the main body.
fn volume(h: &Harness<'static, App>) -> f64 {
    let s = &h.state().session;
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    kangal_core::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .unwrap()
        .volume
}

/// The block [0, 40] x [0, 20] x [0, 10].
fn block(h: &mut Harness<'static, App>) {
    let s = &mut h.state_mut().session;
    profile_sketch(s, [0.0, 0.0, 40.0, 20.0], false);
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    s.click_empty();
}

#[test]
fn mirror_from_the_ribbon_takes_a_plane_clicked_in_the_tree() {
    let mut h = harness();
    block(&mut h);
    h.run_steps(30);
    press(&mut h, "Mirror");
    h.get_by_label("Mirror Definition");
    h.get_by_label("Mirroring element");
    // Nothing selected: the object box stays empty, the current solid (the
    // whole body) is mirrored.
    assert!(h
        .state()
        .session
        .dialog()
        .unwrap()
        .iter()
        .any(|f| f.key == "f_mirror_objects"
            && f.value
                == kangal_core::command::FieldValue::Slot {
                    filled: None,
                    active: false
                }));
    let yz = id_of(&h, "yz plane");
    h.query_all_by_label("yz plane")
        .next()
        .expect("the tree shows the yz plane")
        .click();
    h.run_steps(3);
    assert_eq!(
        row(&h, "f_mirror_element"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(yz)),
            active: false
        }
    );
    assert!(h.state().session.preview.is_some(), "a live preview");
    press(&mut h, "OK");
    h.get_by_label("Mirror.1");
    assert!((volume(&h) - 16000.0).abs() < 1e-6, "{}", volume(&h));
}

#[test]
fn rectangular_pattern_of_a_feature_selected_in_the_tree_with_a_removed_instance() {
    let mut h = harness();
    block(&mut h);
    h.run_steps(30);
    // Pad.1 selected in the tree is the object.
    h.get_by_label("Pad.1").click();
    h.run_steps(3);
    let pad = id_of(&h, "Pad.1");
    press(&mut h, "Rectangular Pattern");
    h.get_by_label("Rectangular Pattern Definition");
    h.get_by_label("First Direction");
    h.get_by_label("Second Direction");
    assert_eq!(
        row(&h, "f_pat_objects"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(pad)),
            active: false
        }
    );
    h.query_all_by_label("yz plane").next().unwrap().click();
    h.run_steps(3);
    let s = &mut h.state_mut().session;
    s.set_field("f_pat_spacing1", FieldValue::Length(50.0));
    s.set_field(
        "f_pat_instance",
        FieldValue::Integer {
            value: 2,
            min: 2,
            max: 3,
        },
    );
    h.run_steps(3);
    press(&mut h, "Remove / Restore");
    assert_eq!(h.state().session.field_text("f_pat_skipped"), "2");
    press(&mut h, "OK");
    h.get_by_label("RectPattern.1");
    // The original and instance 3 (x 100..140): two blocks.
    assert!((volume(&h) - 16000.0).abs() < 1e-6, "{}", volume(&h));
}
