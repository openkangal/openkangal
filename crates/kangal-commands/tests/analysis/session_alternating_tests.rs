// SPDX-License-Identifier: AGPL-3.0-or-later
//! Alternating Field study in the window (docs/design/electro.md): a slice of
//! a copper bar, and the heat of its current in a study of heat.

use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::Status;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::flow_tests::choose as choose_one;
use crate::heat_tests::compute;
use crate::magnetic_tests::{block, pick, solved, HIGH, SIDE};
use crate::material::builtin;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;

const CURRENT: f64 = 500.0;

#[test]
fn the_heat_of_an_alternating_current_goes_into_a_study_of_heat() {
    let mut ws = block("Copper Cu-ETP");
    assert!(ws.disabled_reason("ana_alternating_in").is_some());
    assert!(begin_study(&mut ws, "ana_case_alternating"));
    ws.set_field("f_ana_alternating_frequency", FieldValue::Number(1000.0));
    choose_one(&mut ws, "f_ana_room_cut_z", 3);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_alternating_in"));
    pick(&mut ws, false);
    ws.set_field("f_ana_current_effective", FieldValue::Number(CURRENT));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_alternating_out"));
    pick(&mut ws, true);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let copper = builtin("Copper Cu-ETP").unwrap().full_data();
    let resistivity = copper.resistivity_at(20.0 + ZERO_CELSIUS).unwrap();
    let steady = resistivity * HIGH / (SIDE * SIDE);
    // The skin is 2 mm deep in a bar of 20 mm.
    let ratio = v.numbers["resistance_ratio"][0];
    assert!(ratio > 1.8 && ratio < 6.0, "{ratio}");
    let heat = v.numbers["loss"][0];
    let wanted = CURRENT * CURRENT * steady * ratio;
    assert!((heat / wanted - 1.0).abs() < 1e-3, "{heat} W");
    // Its elements are not made for that skin, and that is said.
    assert!(v.said.iter().any(|s| s.text.contains("The skin of")));

    assert!(ws.run("ana_results"));
    assert_eq!(ws.list_rows("f_ana_eddy_table").len(), 1);
    assert!(ws.preview.is_some());
    ws.cancel();

    assert!(begin_study(&mut ws, "ana_case_heat"));
    choose(&mut ws, "f_ana_feed_losses", "Alternating Field.1");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_fixed_temperature"));
    pick(&mut ws, true);
    ws.set_field("f_ana_degrees", FieldValue::Number(20.0 + ZERO_CELSIUS));
    ws.ok();
    accepted(&ws);
    let warm = compute(&mut ws);
    assert_eq!(warm.flows.len(), 2);
    let [out, made] = [warm.flows[0].heat, warm.flows[1].heat];
    assert!((made / heat - 1.0).abs() < 1e-3, "{made} of {heat} W");
    assert!((out + made).abs() < 0.01 * made, "{out} W");
    assert!(warm.highest > 20.0);
}

#[test]
fn a_current_needs_a_way_out() {
    let mut ws = block("Copper Cu-ETP");
    assert!(begin_study(&mut ws, "ana_case_alternating"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_alternating_in"));
    pick(&mut ws, false);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
}

/// The curves over the frequency, and what a coil asks for when its wire is
/// told.
#[test]
fn a_curve_over_the_frequency_comes_with_the_field() {
    let mut ws = block("Copper Cu-ETP");
    assert!(begin_study(&mut ws, "ana_case_alternating"));
    let asks = |ws: &crate::workspace::Workspace, key: &str| {
        let rows = ws.dialog().unwrap();
        rows.iter().any(|f| f.key == key)
    };
    assert!(!asks(&ws, "f_ana_alternating_points"));
    ws.set_field("f_ana_alternating_over", FieldValue::Bool(true));
    assert!(asks(&ws, "f_ana_alternating_points"));
    ws.set_field("f_ana_alternating_from", FieldValue::Number(50.0));
    ws.set_field("f_ana_alternating_to", FieldValue::Number(5000.0));
    ws.set_field("f_ana_alternating_points", FieldValue::Number(3.0));
    choose_one(&mut ws, "f_ana_room_cut_z", 3);
    ws.ok();
    accepted(&ws);

    assert!(ws.run("ana_alternating_coil"));
    assert!(asks(&ws, "f_ana_coil_filled") && !asks(&ws, "f_ana_coil_diameter"));
    choose_one(&mut ws, "f_ana_coil_wire", 1);
    assert!(!asks(&ws, "f_ana_coil_filled") && asks(&ws, "f_ana_coil_diameter"));
    assert!(asks(&ws, "f_ana_coil_strands"));
    ws.cancel();

    assert!(ws.run("ana_alternating_in"));
    pick(&mut ws, false);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_alternating_out"));
    pick(&mut ws, true);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let line = &v.charts["resistance_over"][0].1;
    assert_eq!(line.len(), 3);
    assert!((line[1][0] / 500.0 - 1.0).abs() < 1e-9);
    // Slow, the resistance is the steady one; the skin of 5 kHz is thin.
    assert!(line[2][1] > 2.0 * line[0][1], "{line:?}");
    assert_eq!(v.tables["over_frequency"].len(), 3);
}

/// The bar of the first test at a voltage, its metal by its skin.
#[test]
fn a_circuit_and_a_skin_come_from_the_window() {
    let mut ws = block("Copper Cu-ETP");
    assert!(begin_study(&mut ws, "ana_case_alternating"));
    ws.set_field("f_ana_alternating_frequency", FieldValue::Number(100_000.0));
    choose_one(&mut ws, "f_ana_room_cut_z", 3);
    ws.ok();
    accepted(&ws);
    for (command, top) in [("ana_alternating_in", false), ("ana_alternating_out", true)] {
        assert!(ws.run(command));
        pick(&mut ws, top);
        ws.ok();
        accepted(&ws);
    }
    assert!(ws.run("ana_circuit"));
    pick(&mut ws, false);
    ws.set_field("f_ana_circuit_effective", FieldValue::Number(1.0));
    ws.set_field("f_ana_circuit_resistance", FieldValue::Number(1.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_skin_rule"));
    pick(&mut ws, false);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    assert_eq!(v.tables["circuits"].len(), 1);
    let (heat, resistance) = (v.numbers["loss"][0], v.numbers["resistance"][0]);
    // 1 V behind 1 ohm, which is far more than the bar has.
    assert!(
        (heat / resistance - 1.0).abs() < 0.02,
        "{heat} {resistance}"
    );
    assert!(v.said.iter().any(|s| s.text.contains("goes by its skin")));
}
