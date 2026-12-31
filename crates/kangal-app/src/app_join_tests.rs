// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of surfaces S1c: two walls joined from the OPERATIONS group of
//! the SURFACE tab, picked in the tree.

use super::tests::{choose_workbench, harness, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::kernel::brep::BodyKind;
use kangal_core::sketch::SketchEntity;
use kangal_core::DVec2;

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

/// Two walls standing on the xy plane, meeting at a corner: a line from
/// the origin along x and one along y, each extruded 20 (set up through
/// the session; the test drives the Join).
pub(super) fn corner_walls(h: &mut Harness<'static, App>) {
    h.run_steps(10);
    let s = &mut h.state_mut().session;
    for end in [DVec2::new(30.0, 0.0), DVec2::new(0.0, 20.0)] {
        s.click_empty();
        assert!(s.run("sketch"));
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let sketch = s.cx.active_sketch.expect("a sketch");
        s.cx.doc
            .sketch_mut(sketch)
            .unwrap()
            .add(SketchEntity::Line {
                a: DVec2::ZERO,
                b: end,
            });
        assert!(s.run("exit_sketch"));
        s.click_empty();
        s.click(sketch, false);
        assert!(s.run("gsd_extrude"));
        s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
        s.ok();
        assert_eq!(s.error, None);
    }
    s.click_empty();
    h.run_steps(3);
}

#[test]
fn two_walls_joined_from_the_surface_tab_picked_in_the_tree() {
    let mut h = harness();
    corner_walls(&mut h);
    choose_workbench(&mut h, "wb_generative_shape_design");
    // Join heads the Join-Healing family of OPERATIONS.
    press(&mut h, "Join");
    assert_eq!(h.state().session.active_id(), Some("gsd_join"));
    h.get_by_label("Join Definition");
    press(&mut h, "Extrude.1");
    press(&mut h, "Extrude.2");
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None, "{:?}", s.error);
    h.get_by_label("Join.1");
    let join = id_of(&h, "Join.1");
    let shape = h.state().session.cx.build.shape(join).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Sheet));
    assert_eq!(shape.solid.shells.len(), 1);
    let area = kangal_core::kernel::measure::sheet_properties(&shape.solid)
        .unwrap()
        .area;
    assert!((area - 1000.0).abs() < 1e-6, "{area}");
    // The walls are hidden: what was joined is hidden.
    let doc = &h.state().session.cx.doc;
    for name in ["Extrude.1", "Extrude.2"] {
        assert!(doc.feature(id_of(&h, name)).unwrap().hidden, "{name}");
    }
}
