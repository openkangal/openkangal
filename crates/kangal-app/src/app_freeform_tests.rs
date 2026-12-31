// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the freeform analysis views: Zebra and Curvature Comb are view
//! toggles, run from the View menu's commands, and never touch the document.

use super::tests::harness;
use kangal_core::command::FieldValue;
use kangal_core::kernel::curve::Curve;
use kangal_core::naming::SubRef;
use kangal_core::sketch::SketchEntity;
use kangal_core::DVec2;

/// A round boss: a circle sketch padded, its circular edge selected.
fn boss_with_selected_edge(h: &mut egui_kittest::Harness<'static, super::App>) {
    let s = &mut h.state_mut().session;
    s.click_empty();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sk = s.cx.active_sketch.unwrap();
    s.cx.doc.sketch_mut(sk).unwrap().add(SketchEntity::Circle {
        center: DVec2::new(0.0, 0.0),
        radius: 15.0,
    });
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    s.click_empty();
    s.run("fit_all");
    let (feature, edge) = {
        let shown = s.visible();
        let shape = shown.solids[0];
        let e = shape
            .solid
            .edges
            .iter()
            .position(|e| !e.seam && !matches!(e.curve, Curve::Line(_)))
            .expect("a circular edge");
        (shape.feature, e)
    };
    s.click_sub(feature, SubRef::Edge(edge), false);
    h.run_steps(30);
}

#[test]
fn zebra_and_comb_toggles_run_in_the_gui_without_panicking() {
    let mut h = harness();
    boss_with_selected_edge(&mut h);
    let features = h.state().session.cx.doc.state.features.len();
    for id in ["view_zebra", "view_curvature_comb"] {
        assert_eq!(h.state().session.checked(id), Some(false), "{id}");
        assert!(h.state_mut().session.run(id), "{id}");
        h.run_steps(10);
        assert_eq!(h.state().session.checked(id), Some(true), "{id}");
    }
    // Both on, turned and zoomed: the frame still paints.
    h.state_mut().viewport.zoom_for_tests(2.0);
    h.run_steps(20);
    // The settings are session state: the document has nothing new.
    assert_eq!(h.state().session.cx.doc.state.features.len(), features);
    for id in ["view_zebra", "view_curvature_comb"] {
        assert!(h.state_mut().session.run(id), "{id}");
        h.run_steps(10);
        assert_eq!(h.state().session.checked(id), Some(false), "{id}");
    }
}

#[test]
fn the_analysis_settings_are_in_options_and_clamped() {
    let mut h = harness();
    assert!(h.state_mut().session.run("options"));
    h.run_steps(5);
    for (key, value) in [
        ("o_zebra_stripes", 1000),
        ("o_zebra_angle", -5),
        ("o_comb_scale", 0),
    ] {
        h.state_mut().session.set_field(
            key,
            FieldValue::Integer {
                value,
                min: 0,
                max: 0,
            },
        );
    }
    h.state_mut().session.ok();
    h.run_steps(5);
    let o = h.state().session.options();
    assert_eq!(
        o.zebra_stripes,
        *kangal_core::options::Options::ZEBRA_STRIPES.end()
    );
    assert_eq!(
        o.zebra_angle,
        *kangal_core::options::Options::ZEBRA_ANGLE.start()
    );
    assert_eq!(
        o.comb_scale,
        *kangal_core::options::Options::COMB_SCALE.start()
    );
}
