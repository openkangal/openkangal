// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the Part Design Edge Fillet: the ribbon button, the dialog
//! with its objects box, edges clicked in the view.

use super::chamfer_tests::block;
use super::tests::{click_at, harness, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, Pick};
use kangal_core::doc::FeatureKind;
use kangal_core::DVec3;

fn objects(h: &Harness<'static, App>) -> Option<Pick> {
    let rows = h.state().session.dialog().expect("the dialog is open");
    match rows.iter().find(|f| f.key == "f_fillet_objects")?.value {
        FieldValue::Slot { filled, .. } => filled,
        _ => None,
    }
}

#[test]
fn edge_fillet_from_the_ribbon_takes_clicked_edges() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    press(&mut h, "Edge Fillet");
    h.get_by_label("Edge Fillet Definition");
    h.get_by_label("Object(s) to fillet");
    h.get_by_label("Radius");
    h.get_by_label("Propagation");
    // A list of Tangency and Minimal, Tangency chosen.
    assert!(h
        .state()
        .session
        .dialog()
        .unwrap()
        .iter()
        .any(|f| f.key == "f_propagation"
            && matches!(f.value, FieldValue::Choice { selected: 0, .. })));
    h.get_by_label("No selection");
    assert_eq!(objects(&h), None, "empty, and no error");
    assert_eq!(h.state().session.error, None);
    // Two edges of the top face, clicked in the view.
    for p in [DVec3::new(40.0, 10.0, 10.0), DVec3::new(20.0, 20.0, 10.0)] {
        let at = h.state().viewport.screen_of(p);
        click_at(&mut h, at);
    }
    assert_eq!(objects(&h), Some(Pick::Several(2)));
    h.get_by_label("2 elements");
    assert!(h.state().session.preview.is_some(), "a live preview");
    // Larger than the block is high: the dialog says why, in words.
    h.state_mut()
        .session
        .set_field("f_fillet_radius", FieldValue::Length(12.0));
    h.run_steps(4);
    assert!(h.state().session.preview.is_none());
    h.get_by_label("Note");
    h.state_mut()
        .session
        .set_field("f_fillet_radius", FieldValue::Length(3.0));
    h.run_steps(4);
    assert!(h.query_all_by_label("Note").next().is_none());
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let fillet = s.cx.doc.state.features.last().unwrap();
    let FeatureKind::EdgeFillet(f) = &fillet.kind else {
        panic!("not an edge fillet")
    };
    assert_eq!(f.objects.len(), 2);
    assert_eq!(f.radius, 3.0);
    // Quarter-round sections of radius 3 along 40 and 20, meeting in a
    // mitre at their common corner (fillet.md §6), within the mesh's
    // faceting.
    let v = s.cx.build.shapes[0].mesh.volume();
    let pi = std::f64::consts::PI;
    let removed = 9.0 * (1.0 - pi / 4.0) * 60.0 - 27.0 * (5.0 / 3.0 - pi / 2.0);
    assert!(
        (v - (8000.0 - removed)).abs() < 1e-2 * removed,
        "{v} vs {}",
        8000.0 - removed
    );
    h.get_by_label("EdgeFillet.1");
}

#[test]
fn cancel_leaves_no_edge_of_the_fillet_dialog_selected() {
    // The edges picked in the dialog are not left selected after Cancel.
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    press(&mut h, "Edge Fillet");
    let at = h.state().viewport.screen_of(DVec3::new(40.0, 10.0, 10.0));
    click_at(&mut h, at);
    assert!(objects(&h).is_some());
    assert!(!h.state().session.cx.selection.is_empty());
    press(&mut h, "Cancel");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    assert!(s.cx.selection.is_empty(), "{:?}", s.cx.selection);
}
