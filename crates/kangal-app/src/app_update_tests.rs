// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of Update Diagnosis: the window opens when a change makes a
//! feature fail, lists it with its reason, and its buttons report to the
//! session.

use super::tests::{harness, press};
use super::App;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::i18n::{tr, Lang};
use kangal_core::sketch::SketchEntity;
use kangal_core::DVec2;

/// A rectangle sketch on the xy plane, then `command` with its two lengths.
fn extruded_rectangle(
    h: &mut Harness<'static, App>,
    (x0, y0): (f64, f64),
    (x1, y1): (f64, f64),
    command: &str,
    first: f64,
    second: f64,
) -> FeatureId {
    let s = &mut h.state_mut().session;
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let p = [
        DVec2::new(x0, y0),
        DVec2::new(x1, y0),
        DVec2::new(x1, y1),
        DVec2::new(x0, y1),
    ];
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run(command));
    s.set_field("f_length", FieldValue::Length(first));
    s.set_field("f_length2", FieldValue::Length(second));
    s.ok();
    assert_eq!(s.error, None);
    s.cx.doc.state.features.last().unwrap().id
}

/// A 60 x 40 x 10 block and a pocket 5 deep over all of it; then the
/// block is redefined 3 thick, so the pocket removes everything and fails.
pub(super) fn failing_part(h: &mut Harness<'static, App>) -> FeatureId {
    let pad = extruded_rectangle(h, (0.0, 0.0), (60.0, 40.0), "pad", 0.0, 10.0);
    let pocket = extruded_rectangle(h, (-10.0, -10.0), (70.0, 50.0), "pocket", 5.0, 0.0);
    let s = &mut h.state_mut().session;
    assert!(s.update_diagnosis().is_none());
    s.activate(pad);
    s.set_field("f_length2", FieldValue::Length(3.0));
    s.ok();
    assert_eq!(s.failed_features(), vec![pocket]);
    h.run_steps(5);
    pocket
}

#[test]
fn the_update_diagnosis_window_deletes_the_selected_feature() {
    let mut h = harness();
    let pocket = failing_part(&mut h);
    assert!(h.query_by_label("Update Diagnosis").is_some(), "the window");
    assert!(h.query_by_label(tr(Lang::En, "err_pocket_empty")).is_some());
    press(&mut h, "Delete");
    h.run_steps(3);
    assert_eq!(
        h.state().session.active_id(),
        Some("delete"),
        "the Delete dialog"
    );
    press(&mut h, "OK");
    h.run_steps(3);
    let s = &h.state().session;
    assert!(s.cx.doc.feature(pocket).is_none());
    assert!(s.update_diagnosis().is_none());
    assert!(h.query_by_label("Update Diagnosis").is_none());
}

#[test]
fn edit_opens_the_dialog_and_close_closes_the_window() {
    let mut h = harness();
    let pocket = failing_part(&mut h);
    press(&mut h, "Close");
    assert!(h.state().session.update_diagnosis().is_none());
    h.state_mut().session.run("update_diagnosis");
    h.run_steps(3);
    press(&mut h, "Edit...");
    h.run_steps(3);
    let s = &h.state().session;
    assert!(s.update_diagnosis().is_none());
    assert_eq!(s.editing(), Some(pocket));
}

/// Manual update: a 60 x 40 x 10 block, the mode Manual, the block redefined
/// 20 thick: the pad is marked, the Update button enabled.
pub(super) fn pending_manual_update(h: &mut Harness<'static, App>) -> FeatureId {
    let pad = extruded_rectangle(h, (0.0, 0.0), (60.0, 40.0), "pad", 10.0, 0.0);
    let s = &mut h.state_mut().session;
    let mut o = s.options().clone();
    o.manual_update = true;
    s.set_options(o);
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.to_update(), &[pad]);
    s.click_empty();
    h.run_steps(5);
    pad
}

#[test]
fn the_update_button_runs_a_manual_update() {
    let mut h = harness();
    let enabled =
        |h: &Harness<'static, App>| !h.get_by_label("Update").accesskit_node().is_disabled();
    h.run_steps(3);
    assert!(!enabled(&h), "nothing to update yet");
    let pad = pending_manual_update(&mut h);
    let top = |h: &Harness<'static, App>| {
        let shape = h.state().session.cx.build.shape(pad).unwrap();
        shape.mesh.bounds().unwrap().1.z
    };
    assert!((top(&h) - 10.0).abs() < 1e-9, "the last built shape");
    assert!(enabled(&h));
    press(&mut h, "Update");
    h.run_steps(3);
    assert!(!h.state().session.needs_update());
    assert!((top(&h) - 20.0).abs() < 1e-9);
    assert!(!enabled(&h));
}
