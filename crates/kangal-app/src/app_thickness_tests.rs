// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI test of the Part Design Thickness: the ribbon button, the Thickness
//! Definition dialog with its two face boxes, a face clicked in the view.

use super::chamfer_tests::block;
use super::tests::{click_at, harness, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, Pick};
use kangal_core::doc::FeatureKind;
use kangal_core::DVec3;

fn faces(h: &Harness<'static, App>) -> Option<Pick> {
    let rows = h.state().session.dialog().expect("the dialog is open");
    match rows.iter().find(|f| f.key == "f_thickness_faces")?.value {
        FieldValue::Slot { filled, .. } => filled,
        _ => None,
    }
}

#[test]
fn thickness_from_the_ribbon_thickens_a_clicked_face() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    press(&mut h, "Thickness");
    h.get_by_label("Thickness Definition");
    h.get_by_label("Default thickness");
    h.get_by_label("Default thickness faces");
    h.get_by_label("Other thickness faces");
    h.get_by_label("Other thickness");
    assert_eq!(faces(&h), None, "empty, and no error");
    assert_eq!(h.state().session.error, None);
    assert!(h.state().session.preview.is_none());
    // The top face, clicked in the view: previewed at once.
    let at = h.state().viewport.screen_of(DVec3::new(20.0, 10.0, 10.0));
    click_at(&mut h, at);
    assert!(matches!(faces(&h), Some(Pick::Sub(..))), "{:?}", faces(&h));
    assert!(h.state().session.preview.is_some());
    // Too far in: the dialog says why, in words.
    h.state_mut()
        .session
        .set_field("f_thickness_value", FieldValue::Length(-12.0));
    h.run_steps(4);
    assert!(h.state().session.preview.is_none());
    h.get_by_label("Note");
    // Material removed from the top.
    h.state_mut()
        .session
        .set_field("f_thickness_value", FieldValue::Length(-2.0));
    h.run_steps(4);
    assert!(h.query_all_by_label("Note").next().is_none());
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let feature = s.cx.doc.state.features.last().unwrap();
    let FeatureKind::Thickness(t) = &feature.kind else {
        panic!("not a thickness")
    };
    assert_eq!(t.faces.len(), 1);
    assert_eq!(t.thickness, -2.0);
    // 40 x 20 x 10 thinned to 8.
    let v = s.cx.build.shapes[0].mesh.volume();
    let expected = 40.0 * 20.0 * 8.0;
    assert!((v - expected).abs() < 1e-6, "{v} vs {expected}");
    h.get_by_label("Thickness.1");
}
