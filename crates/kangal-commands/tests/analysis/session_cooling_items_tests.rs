// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cooling Item, Part by Resistances and Who Warms Whom in the window
//! (docs/design/cooling-items.md): a steel bar of 120 by 20 by 10, warm at one
//! end and cooled at the other.

use super::flow_tests::choose;
use super::heat_tests::{case, compute as compute_heat, material, put, ENDS, SECTION};
use super::load_scatter_tests::{compute, take, values};
use crate::analysis::{FormCell, HeatValues, Weight};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::bars::{analysis_of, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

const AIR: f64 = 20.0;

fn notes(ws: &Workspace) -> String {
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    study.solution.as_ref().unwrap().notes.join("; ")
}

/// K/W along the bar at about `celsius`.
fn along(ws: &Workspace, celsius: f64) -> f64 {
    let k = material(ws).full_data();
    let k = k.conductivity_at(ZERO_CELSIUS + celsius).unwrap()[0];
    LENGTH / 1000.0 / (k * SECTION)
}

/// `watts` into one end, and an item of `kind` on the other.
fn cooled(watts: f64, kind: usize, set: &[(&str, f64)]) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    case(&mut ws, "ana_case_heat", &[]);
    put(&mut ws, "ana_heat_flow", 0, &[("f_ana_heat_flow", watts)]);
    assert!(ws.run("ana_cooling_item"));
    click_at(&mut ws, ENDS[1].0, ENDS[1].1);
    choose(&mut ws, "f_ana_cool_kind", kind);
    ws.set_field("f_ana_cool_around", FieldValue::Number(AIR + ZERO_CELSIUS));
    for (key, value) in set {
        ws.set_field(key, FieldValue::Number(*value));
    }
    ws.ok();
    accepted(&ws);
    ws
}

fn failure(ws: &mut Workspace) -> String {
    assert!(ws.run("ana_compute"));
    ws.ok();
    let failed = ws.cx.analysis.failed.values().map(|f| f.1.clone());
    failed.collect::<Vec<_>>().join("; ")
}

fn is_near(found: f64, known: f64, off: f64) {
    assert!((found - known).abs() < off, "{found} for {known}");
}

#[test]
fn a_sink_by_its_resistance() {
    let mut ws = cooled(2.0, 0, &[("f_ana_cool_resistance", 5.0)]);
    let v: HeatValues = compute_heat(&mut ws);
    is_near(v.lowest, AIR + 10.0, 1e-3);
    is_near(v.highest, AIR + 10.0 + 2.0 * along(&ws, 40.0), 0.3);
    assert!(notes(&ws).contains("takes 2.00 W"), "{}", notes(&ws));
}

#[test]
fn what_is_not_typed_is_asked_for() {
    let mut ws = cooled(2.0, 0, &[]);
    let why = failure(&mut ws);
    assert!(why.contains("resistance is not known yet"), "{why}");
}

/// A pipe of at most 1 W under 2 W dries out; one of 3 W carries them.
#[test]
fn a_pipe_dries_out() {
    let set = |most: f64| {
        [
            ("f_ana_cool_pipe", 1.0),
            ("f_ana_cool_pipe_most", most),
            ("f_ana_cool_beyond", 4.0),
        ]
    };
    let mut ws = cooled(2.0, 3, &set(1.0));
    let why = failure(&mut ws);
    assert!(why.contains("dries out"), "{why}");
    let mut ws = cooled(2.0, 3, &set(3.0));
    let v = compute_heat(&mut ws);
    is_near(v.lowest, AIR + 10.0, 1e-3);
    assert!(notes(&ws).contains("67 % of the most"), "{}", notes(&ws));
}

/// The module of 68 K, 6 A and 15.4 V at 300 K, with 0.3 K/W behind it in air
/// of 298 K: 274.02 K under 20 W at 5.12 A.
#[test]
fn a_peltier_cooler() {
    let set = [
        ("f_ana_cool_around", 298.0),
        ("f_ana_cool_current", 5.12),
        ("f_ana_cool_apart", 68.0),
        ("f_ana_cool_amps", 6.0),
        ("f_ana_cool_volts", 15.4),
        ("f_ana_cool_hot", 300.0),
        ("f_ana_cool_beyond", 0.3),
    ];
    let mut ws = cooled(20.0, 4, &set);
    let v = compute_heat(&mut ws);
    is_near(v.lowest, 274.0204 - ZERO_CELSIUS, 0.01);
    assert!(notes(&ws).contains("at 5.12 A"), "{}", notes(&ws));
}

/// 5 W with 8 K/W down, on a bar whose other end gives off through 6 K/W.
#[test]
fn a_component_on_the_bar() {
    let mut ws = analysis_of(Made::OneBody);
    case(&mut ws, "ana_case_heat", &[]);
    let film = 1.0 / (6.0 * SECTION);
    let air = [("f_ana_film", film), ("f_ana_around", AIR + ZERO_CELSIUS)];
    put(&mut ws, "ana_convection", 1, &air);
    let part = [("f_ana_two_power", 5.0), ("f_ana_two_down", 8.0)];
    put(&mut ws, "ana_part_by_resistances", 0, &part);
    let v = compute_heat(&mut ws);
    is_near(v.lowest, AIR + 30.0, 1e-3);
    let inside = format!("{:.1} \u{b0}C inside", v.highest + 40.0);
    assert!(notes(&ws).contains(&inside), "{inside}: {}", notes(&ws));
}

/// Heat through the far end warms it by the way along the bar for each W, and
/// what is made inside by half of it.
#[test]
fn who_warms_the_bar() {
    let mut ws = analysis_of(Made::OneBody);
    case(&mut ws, "ana_case_heat", &[]);
    let cold = [("f_ana_degrees", AIR + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 0, &cold);
    put(&mut ws, "ana_heat_flow", 1, &[("f_ana_heat_flow", 0.5)]);
    assert!(ws.run("ana_heat_source"));
    ws.set_field("f_ana_heat_made", FieldValue::Number(0.4));
    ws.ok();
    accepted(&ws);
    compute_heat(&mut ws);
    let whole = along(&ws, AIR);

    assert!(begin_study(&mut ws, "ana_case_who_warms_whom"));
    take(&mut ws, "f_ana_feed_told_heats", "Steady Heat.1");
    ws.set_field("f_ana_whom_limited", FieldValue::Bool(true));
    ws.set_field(
        "f_ana_whom_limit",
        FieldValue::Number(AIR + 5.0 + ZERO_CELSIUS),
    );
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let v = values(&ws);
    // The steel conducts a little less when it is warm.
    is_near(v.numbers["strongest"][0] / whole, 1.0, 0.02);
    let by = |row: &Vec<FormCell>| match row[2] {
        FormCell::Number(v) => v,
        FormCell::Text(_) => 0.0,
    };
    let table = &v.tables["whom"];
    assert!(table.iter().any(|r| (by(r) / whole - 0.5).abs() < 0.02));
    assert_eq!(v.tables["limits"].len(), 1);
    let rise = whole * (0.5 + 0.2);
    is_near(v.numbers["reserve"][0], 5.0 - rise, 0.1 * rise);
    let is_over = rise > 5.0;
    let critical = v.said.iter().any(|s| s.weight == Weight::Critical);
    assert_eq!(critical, is_over);
}
