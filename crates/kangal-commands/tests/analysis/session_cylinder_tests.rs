// SPDX-License-Identifier: AGPL-3.0-or-later
//! Engine Cylinder, Fuel Cell and Coated Channel in the window (docs/design/cylinder.md,
//! gas-cells.md, coated-channels.md).

use crate::analysis::{FormValues, Weight};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, Made};
use crate::bladed_wheel_tests::{change, solved};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::flow_tests::choose;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

fn close(v: &FormValues, id: &str, want: f64, part: f64) {
    let own = v.numbers[id][0];
    assert!((own / want - 1.0).abs() < part, "{id}: {own} is not {want}");
}

fn begun(command: &str) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, command));
    ws
}

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

#[test]
fn a_cylinder_is_worked_out() {
    let mut ws = begun("ana_case_cylinder");
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    // Of a real engine of this size some 25 to 45 % with the valves shut, 40 to 90 bar.
    let own = |id: &str| v.numbers[id][0];
    assert!((25.0..45.0).contains(&own("efficiency")));
    assert!((4.0..9.0).contains(&own("top_pressure")));
    // A cycle in two turns.
    close(&v, "power", own("work") * 25.0, 1e-9);
    close(
        &v,
        "moment",
        own("work") / (4.0 * std::f64::consts::PI),
        1e-9,
    );
    assert_eq!(v.tables["by_walls"].len(), 3);
    assert!(v.charts["warmth"].len() == 3 && !v.numbers.contains_key("knock_sum"));
    // A wait has to be typed, then it knocks when it is short.
    let id = ws.current_study().unwrap();
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    choose(&mut ws, "f_ana_cyl_knock", 1);
    number(&mut ws, "f_ana_cyl_wait", 1e-6);
    number(&mut ws, "f_ana_cyl_wait_n", 1.5);
    number(&mut ws, "f_ana_cyl_wait_b", 8000.0);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    assert_eq!(v.said[0].weight, Weight::Critical);
    assert!(v.numbers.contains_key("knock_at"));
}

/// 80 °C, 1.5 bar, saturated, 1 A/cm² of 2: worked by hand.
#[test]
fn a_fuel_cell_is_worked_out() {
    let mut ws = begun("ana_case_gas_cell");
    ws.set_field("f_ana_gcell_limited", FieldValue::Bool(true));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    close(&v, "each", 0.733_770, 2e-5);
    close(&v, "power", 50.0 * 100.0 * 0.733_770, 2e-5);
    close(&v, "heat", 50.0 * 100.0 * 0.747_439, 2e-5);
    close(&v, "hydrogen", 52.2328e-3 * 3600.0, 1e-4);
    change(&mut ws, "f_ana_gcell_along", FieldValue::Bool(true));
    let v = solved(&mut ws);
    // Less than at the inlet: the air gets poorer.
    assert!(v.numbers["each"][0] < 0.733 && v.numbers["uneven"][0] > 1.05);
    assert!(v.charts.contains_key("along"));
}

/// A wall as fast as the gas spreads, over half of the way in which it does.
#[test]
fn a_coated_channel_is_worked_out() {
    let mut ws = begun("ana_case_coated");
    // Carbon monoxide at 600 K and 1 atm.
    let spreads = 20.8e-6 * (600.0f64 / 293.15).powf(1.75);
    let radius: f64 = 0.5e-3;
    let length = 0.5 * radius * radius * 2.0 / spreads;
    number(&mut ws, "f_ana_coat_speed", 1000.0);
    number(&mut ws, "f_ana_coat_length", 1000.0 * length);
    number(&mut ws, "f_ana_coat_wall", 1000.0 * spreads / radius);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    close(&v, "taken", 100.0 * (1.0 - 0.255_004), 1e-3);
    close(&v, "by_hand", 100.0 * (1.0 - 0.274_477), 1e-3);
    // Without a number for the wall there is no answer.
    change(&mut ws, "f_ana_coat_wall", FieldValue::Number(0.0));
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
}
