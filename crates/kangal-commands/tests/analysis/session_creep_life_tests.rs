// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep Life study in the window (docs/design/creep-life.md): a tube under
//! pressure in the heat, against the equations of its material by hand.

use crate::analysis::{FormValues, Weight};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::fatigue_tests::{edit, material};
use crate::results_tests::set_choice;
use crate::rings::{click_round, number, ring, solved};
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;

const RADII: [f64; 2] = [10.0, 15.0];
/// MPa.
const PRESSURE: f64 = 20.0;
const KELVIN: f64 = 1000.0;

/// Hours until alloy 800H breaks, by the equation of its report.
fn hours(stress: f64) -> f64 {
    10f64.powf(-18.452 + (34_025.8 - 6431.06 * stress.log10()) / KELVIN)
}

/// Its smallest creep rate, 1/h.
fn rate(stress: f64) -> f64 {
    10f64.powf(28.8437 - 2.0 + (7569.45 * stress.log10() - 45_998.4) / KELVIN)
}

fn near(v: &FormValues, id: &str, want: f64, within: f64) {
    let got = v.numbers[id][0];
    assert!((got / want - 1.0).abs() < within, "{id}: {got} for {want}");
}

/// The solved tube and its largest von Mises stress.
fn tube() -> (Workspace, f64) {
    let mut ws = ring(RADII, 10.0, |_| (), 3.0);
    material(&mut ws, "Alloy 800H");
    assert!(ws.run("ana_pressure"));
    click_round(&mut ws, RADII[0]);
    number(&mut ws, "f_ana_pressure", PRESSURE);
    ws.ok();
    accepted(&ws);
    let largest = solve(&mut ws).max_von_mises;
    // A thick ring with free ends, at its bore.
    let [a, b] = RADII.map(|r| r * r);
    let hoop = PRESSURE * (a + b) / (b - a);
    let by_hand = (hoop * hoop + PRESSURE * PRESSURE + hoop * PRESSURE).sqrt();
    assert!(
        (largest / by_hand - 1.0).abs() < 0.04,
        "{largest} for {by_hand}"
    );
    (ws, largest)
}

#[test]
fn a_tube_under_pressure_lasts_as_its_material_says() {
    let (mut ws, stress) = tube();
    assert!(begin_study(&mut ws, "ana_case_creep_life"));
    number(&mut ws, "f_ana_creep_temperature", KELVIN);
    number(&mut ws, "f_ana_creep_errors", 0.0);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    near(&v, "life_hours", hours(stress), 0.01);
    near(&v, "used", 1000.0 / hours(stress), 0.01);
    near(&v, "strain", 100.0 * 1000.0 * rate(stress), 0.02);
    near(&v, "strain_hours", 0.01 / rate(stress), 0.02);
    assert_eq!(v.numbers["by_cycles"][0], 0.0);
    assert!(v.said.iter().all(|n| n.weight != Weight::Critical));

    // Half the pressure for the second half of the run, by tables.
    edit(&mut ws);
    set_choice(&mut ws, "f_ana_creep_loads", "ana_creep_loads_table");
    set_choice(&mut ws, "f_ana_creep_heat", "ana_creep_heat_table");
    ws.set_field_text("f_ana_course_loads", "0 1; 500 1; 500 0.7; 1000 0.7");
    assert_eq!(ws.error, None);
    // Falling hours are refused, and the text before stays.
    ws.set_field_text("f_ana_course_heat", "5 700; 2 700");
    assert!(ws.error.is_some());
    ws.set_field_text("f_ana_course_heat", "0 726.85; 1000 726.85");
    assert_eq!(ws.error, None);
    let chart = |f: &crate::command::Field| matches!(f.value, FieldValue::Chart);
    let charts = ws.dialog().unwrap().iter().filter(|f| chart(f)).count();
    assert_eq!(charts, 2);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let used = 500.0 / hours(stress) + 500.0 / hours(0.7 * stress);
    near(&v, "used", used, 0.01);
    assert_eq!(v.tables["pieces"].len(), 2, "{:?}", v.tables["pieces"]);
}

/// A steel without rupture values: said by name, no number.
#[test]
fn a_material_without_creep_values_is_refused_by_name() {
    let (mut ws, _) = tube();
    material(&mut ws, "Steel S355");
    solve(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_creep_life"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    if ws.active_id().is_some() {
        ws.cancel();
    }
    let status = ws.analysis_status();
    let up = crate::analysis_state::Status::UpToDate;
    assert_ne!(status, Some(up));
}
