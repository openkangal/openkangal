// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of Translation, Rotation and Symmetry: the TRANSFORM family on
//! the ribbon, the dialog with its reference box filled from the tree and from
//! a sketch line clicked in the view.

use super::shaft_tests::profile_sketch;
use super::tests::{click_at, harness, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, Pick};
use kangal_core::sketch::{ElementId, SketchEntity};
use kangal_core::{DVec2, DVec3};

/// The box of the body's solid.
fn bounds(h: &Harness<'static, App>) -> (DVec3, DVec3) {
    let s = &h.state().session;
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    kangal_core::body::bounds(&s.cx.build.shapes[0].solid).unwrap()
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.abs_diff_eq(b, 1e-6)
}

/// The block [0, 40] x [0, 30] x [0, 10], padded through the session.
fn block(h: &mut Harness<'static, App>) {
    let s = &mut h.state_mut().session;
    profile_sketch(s, [0.0, 0.0, 40.0, 30.0], false);
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    s.click_empty();
}

#[test]
fn translation_from_the_ribbon_takes_a_plane_clicked_in_the_tree() {
    let mut h = harness();
    block(&mut h);
    h.run_steps(60);
    press(&mut h, "Translation");
    h.get_by_label("Translate Definition");
    h.get_by_label("Vector definition");
    let xy = h.state().session.cx.doc.state.features[0].id;
    // The tree row of the xy plane fills the Direction box.
    h.query_all_by_label("xy plane")
        .next()
        .expect("the tree shows the xy plane")
        .click();
    h.run_steps(3);
    let direction = h
        .state()
        .session
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_tr_direction")
        .unwrap()
        .value;
    assert_eq!(
        direction,
        FieldValue::Slot {
            filled: Some(Pick::Feature(xy)),
            active: true
        }
    );
    assert!(h.state().session.preview.is_some(), "a live preview");
    press(&mut h, "OK");
    let (lo, hi) = bounds(&h);
    assert!(near(lo, DVec3::new(0.0, 0.0, 10.0)), "{lo}");
    assert!(near(hi, DVec3::new(40.0, 30.0, 20.0)), "{hi}");
    h.get_by_label("Translate.1");
    assert_eq!(h.state().session.active_id(), None);
}

#[test]
fn symmetry_takes_a_sketch_line_clicked_in_the_view() {
    let mut h = harness();
    block(&mut h);
    // A line y = -10 along x, in a sketch of its own.
    let lines = {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let sk = s.cx.active_sketch.unwrap();
        s.cx.doc.sketch_mut(sk).unwrap().add(SketchEntity::Line {
            a: DVec2::new(-20.0, -10.0),
            b: DVec2::new(60.0, -10.0),
        });
        s.run("exit_sketch");
        s.click_empty();
        s.run("fit_all");
        sk
    };
    h.run_steps(60);
    // The Sketcher's Symmetry has the same name: open this family's flyout.
    let family = kangal_core::workbench::family("fam_part_transform").unwrap();
    press(
        &mut h,
        &super::family_arrow_label(kangal_core::i18n::Lang::En, family),
    );
    press(&mut h, "Symmetry");
    h.get_by_label("Symmetry Definition");
    h.get_by_label("Given by the reference");
    let at = h.state().viewport.screen_of(DVec3::new(-15.0, -10.0, 0.0));
    click_at(&mut h, at);
    let reference = h
        .state()
        .session
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_sym_reference")
        .unwrap()
        .value;
    assert_eq!(
        reference,
        FieldValue::Slot {
            filled: Some(Pick::Element(lines, ElementId(1))),
            active: true
        }
    );
    h.get_by_label("Half turn about a line");
    press(&mut h, "OK");
    // A half turn about y = -10, z = 0: y -> -20 - y, z -> -z.
    let (lo, hi) = bounds(&h);
    assert!(near(lo, DVec3::new(0.0, -50.0, -10.0)), "{lo}");
    assert!(near(hi, DVec3::new(40.0, -20.0, 0.0)), "{hi}");
}

#[test]
fn the_types_and_modes_of_a_tool_have_a_row() {
    let mut h = harness();
    block(&mut h);
    h.run_steps(60);
    // An axis system has two types, Standard and Euler angles.
    assert!(h.state_mut().session.run("axis_system"));
    h.run_steps(5);
    assert_eq!(h.state().session.active_id(), Some("axis_system"));
    h.get_by_label("Axis system type");
    let rows = h.state().session.dialog().unwrap();
    assert!(rows.iter().any(|f| f.key == "f_as_type"));
    // Rotation has three modes (Axis-Angle, Axis-Two Elements, Three
    // Points): its row is shown.
    press(&mut h, "Cancel");
    press(&mut h, "Rotation");
    h.get_by_label("Rotate Definition");
    h.get_by_label("Definition mode");
}
