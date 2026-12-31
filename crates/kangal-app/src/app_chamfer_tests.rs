// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the Part Design Chamfer: the ribbon button, the dialog with
//! its objects box, edges clicked in the view.

use super::tests::{click_at, harness, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, Pick};
use kangal_core::doc::FeatureKind;
use kangal_core::session::Session;
use kangal_core::sketch::SketchEntity;
use kangal_core::{DVec2, DVec3};

/// A 40 x 20 x 10 block on the xy plane.
pub(super) fn block(s: &mut Session) {
    s.click_empty();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sk = s.cx.active_sketch.unwrap();
    let p = [
        DVec2::new(0.0, 0.0),
        DVec2::new(40.0, 0.0),
        DVec2::new(40.0, 20.0),
        DVec2::new(0.0, 20.0),
    ];
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    for i in 0..4 {
        sketch.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    s.click_empty();
    s.run("fit_all");
}

fn objects(h: &Harness<'static, App>) -> Option<Pick> {
    let rows = h.state().session.dialog().expect("the dialog is open");
    match rows.iter().find(|f| f.key == "f_chamfer_objects")?.value {
        FieldValue::Slot { filled, .. } => filled,
        _ => None,
    }
}

#[test]
fn chamfer_from_the_ribbon_takes_clicked_edges() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    press(&mut h, "Chamfer");
    h.get_by_label("Chamfer Definition");
    h.get_by_label("Object(s) to chamfer");
    h.get_by_label("Length 1");
    h.get_by_label("Angle");
    // The objects box starts empty; the boxes of refinements (reversed edges,
    // limits) are under More, closed.
    assert_eq!(h.get_all_by_label("No selection").count(), 1);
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
    // The Mode list changes the third row.
    // The Mode list by its value: the workbench switcher is a list too.
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| {
            n.accesskit_node()
                .value()
                .is_some_and(|v| v == "Length1/Angle")
        })
        .expect("the Mode list")
        .click();
    h.run_steps(3);
    press(&mut h, "Length1/Length2");
    h.run_steps(4);
    h.get_by_label("Length 2");
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let chamfer = s.cx.doc.state.features.last().unwrap();
    let FeatureKind::Chamfer(c) = &chamfer.kind else {
        panic!("not a chamfer")
    };
    assert_eq!(c.objects.len(), 2);
    // 1 x 1 mm along 20 and 40, mitred at their common corner.
    let v = s.cx.build.shapes[0].mesh.volume();
    let expected = 8000.0 - 0.5 * (20.0 + 40.0) + 1.0 / 3.0;
    assert!((v - expected).abs() < 1e-6, "{v} vs {expected}");
    h.get_by_label("Chamfer.1");
}
