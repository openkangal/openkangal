// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI test of dimensions measured along H or V: the Constraint tool's Measure
//! direction row clicked in its settings window, two points picked, the
//! dimension added and edited.

use super::tests::{click_at, on_xy, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::sketch::{ConstraintKind, Measure};

#[test]
fn a_horizontal_dimension_between_two_points_is_made_from_the_ribbon() {
    let app = App::with_files(Box::new(MemoryFiles::default()));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut App| app.root(ui), app);
    h.run_steps(3);
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(60);
    // Two points, drawn with the Point tool.
    for (x, y) in [(10.0, 5.0), (40.0, 25.0)] {
        let s = &mut h.state_mut().session;
        s.run("point");
        s.point(kangal_core::DVec2::new(x, y), 0.0);
        s.cancel();
    }
    h.run_steps(3);
    // Constraint, the Horizontal measure direction, then the two points.
    press(&mut h, "Constraint");
    h.get_by_label("Constraint Settings");
    h.get_by_role(egui::accesskit::Role::ComboBox).click();
    h.run_steps(3);
    press(&mut h, "Horizontal Measure Direction");
    for (x, y) in [(10.0, 5.0), (40.0, 25.0)] {
        let at = on_xy(&h, x, y);
        click_at(&mut h, at);
    }
    let s = &h.state().session;
    let sketch = s.cx.active_sketch.unwrap();
    let kinds: Vec<_> =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .iter()
            .map(|c| c.kind.clone())
            .collect();
    assert!(
        matches!(
            kinds.as_slice(),
            [ConstraintKind::DirectedDistance { value, dir: Measure::Horizontal, .. }]
                if (value - 30.0).abs() < 0.5
        ),
        "{kinds:?}"
    );
    // The value is a dimension on the sketch: one degree of freedom less.
    assert_eq!(s.sketch_solved.as_ref().unwrap().dof, 3);
}
