// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports that press but do not pull (docs/design/analysis-options.md, "Only
//! presses"), in the window: a steel bar of 120 by 20 by 10 on a floor.

use crate::analysis::{Restraint, StaticValues};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::{accepted, solve, tree_row};
use crate::workspace::Workspace;
use glam::DVec3;

const ONLY: &str = "f_ana_only_presses";

fn slider(ws: &mut Workspace, at: DVec3, n: DVec3, only: bool) {
    assert!(ws.run("ana_slider"));
    click_at(ws, at, n);
    if only {
        ws.set_field(ONLY, FieldValue::Bool(true));
    }
    ws.ok();
    accepted(ws);
}

/// The bar on a floor under 1 MPa from above, that is 20 N/mm, lifted at one
/// end by 600 N: it leaves the floor over 2 F / q = 60 mm.
fn lifted(only: bool) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    slider(&mut ws, DVec3::new(60.0, 10.0, 0.0), -DVec3::Z, only);
    slider(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X, false);
    slider(&mut ws, DVec3::new(60.0, 0.0, 5.0), -DVec3::Y, false);
    assert!(ws.run("ana_pressure"));
    click_at(&mut ws, DVec3::new(60.0, 10.0, 10.0), DVec3::Z);
    ws.set_field("f_ana_pressure", FieldValue::Number(1.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_force"));
    click_at(&mut ws, DVec3::new(0.0, 10.0, 5.0), -DVec3::X);
    ws.set_field("f_ana_force_z", FieldValue::Number(600.0));
    ws.ok();
    accepted(&ws);
    ws
}

fn floor(v: &StaticValues) -> f64 {
    v.reactions[0].force[2]
}

#[test]
fn a_bar_on_a_floor_is_lifted_at_its_end() {
    let mut held = lifted(false);
    let stuck = solve(&mut held);
    let mut ws = lifted(true);
    let v = solve(&mut ws);
    // The floor carries what the lift leaves of 2400 N, either way.
    for v in [&stuck, &v] {
        assert!((floor(v) - 1800.0).abs() < 1.0, "{v:?}");
    }
    // q a^4 / 24 E I of a slender beam.
    let inertia = 20.0 * 1000.0 / 12.0;
    let steel = crate::material::builtin("Steel").unwrap().young_modulus;
    let rise = 20.0 * 60f64.powi(4) / (24.0 * steel * inertia);
    let up = v.max_displacement;
    assert!((up / rise - 1.0).abs() < 0.15, "{up} for {rise}");
    assert!(v.max_displacement_at[0] < 1.0, "{v:?}");
    // A floor that pulls keeps the bar down.
    assert!(stuck.max_displacement < 0.1 * up, "{stuck:?}");
}

#[test]
fn the_choice_is_kept_and_refused_where_it_cannot_count() {
    let mut ws = lifted(true);
    let of = |ws: &Workspace| ws.cx.doc.analysis().unwrap().studies[0].restraints[0].clone();
    let resting = Restraint::Resting {
        across: None,
        along: 0.0,
    };
    assert_eq!(
        (of(&ws).what, of(&ws).name.as_str()),
        (resting, "Surface Slider.1")
    );
    // Opened again it is still the slider, with the choice on.
    let row = tree_row(&ws, "Surface Slider.1").item.unwrap();
    ws.click(row, false);
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.active_id(), Some("ana_slider"));
    let on = |ws: &Workspace| {
        let rows = ws.dialog().unwrap();
        rows.iter().find(|f| f.key == ONLY).unwrap().value
    };
    assert_eq!(on(&ws), FieldValue::Bool(true));
    ws.set_field(ONLY, FieldValue::Bool(false));
    ws.ok();
    accepted(&ws);
    assert_eq!(of(&ws).what, Restraint::SurfaceSlider);
    // Vibrations go both ways.
    ws.click_empty();
    assert!(begin_study(&mut ws, "ana_case_frequency"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_elastic"));
    click_at(&mut ws, DVec3::new(60.0, 10.0, 0.0), -DVec3::Z);
    assert_eq!(ws.ok_ready(), Some(Ok(())));
    ws.set_field(ONLY, FieldValue::Bool(true));
    assert_eq!(ws.ok_ready(), Some(Err("err_ana_only_presses")));
    ws.cancel();
}

/// What is lifted off altogether has nothing that holds it.
#[test]
fn a_bar_pulled_off_the_floor_is_refused() {
    let mut ws = lifted(true);
    let row = tree_row(&ws, "Distributed Force.1").item.unwrap();
    ws.click(row, false);
    assert!(ws.run("ana_edit"));
    ws.set_field("f_ana_force_z", FieldValue::Number(5000.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    ws.cancel();
    let Some(Status::Failed(why)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(why.contains("lift the part off"), "{why}");
}
