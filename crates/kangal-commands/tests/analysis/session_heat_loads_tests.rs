// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loads of heat that follow the part or the time, in the window
//! (docs/design/heat.md, "In the window"): still air, views, a moving spot,
//! a table over time, an electric current.

use crate::analysis::{HeatPass, HeatValues, Load, Sees};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::bars::{analysis_of, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::heat_tests::{case, compute, far_side, material, put, SECTION};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_analysis::heat::{Fluid, Surface};

const HOT: f64 = 100.0;

/// The bar with one end at 100 °C.
fn heated() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    case(&mut ws, "ana_case_heat", &[]);
    let to = [("f_ana_degrees", HOT + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 0, &to);
    ws
}

/// Row `key` of the open dialog is set to choice `selected` of `options`.
fn choose(ws: &mut Workspace, key: &str, options: &'static [&'static str], selected: usize) {
    ws.set_field(key, FieldValue::Choice { options, selected });
}

fn at_far_end(ws: &mut Workspace, command: &str) {
    assert!(ws.run(command), "{command}");
    click_at(ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
}

/// The end of the bar is a wall 10 mm high for the air.
#[test]
fn still_air_finds_its_film() {
    let mut ws = heated();
    at_far_end(&mut ws, "ana_convection");
    let ways = &["ana_film_given", "ana_film_still_air"];
    choose(&mut ws, "f_ana_film_from", ways, 1);
    assert!(ws.dialog().unwrap().iter().all(|f| f.key != "f_ana_film"));
    ws.set_field("f_ana_around", FieldValue::Number(20.0 + ZERO_CELSIUS));
    ws.ok();
    accepted(&ws);
    let v = compute(&mut ws);
    let wall = Surface::Upright { height: 10.0 };
    let film = |t: f64| {
        let [t, around] = [t, 20.0].map(|c| c + ZERO_CELSIUS);
        1e3 * wall.film(&Fluid::air(), t, around)
    };
    let cold = far_side(&material(&ws), HOT, 20.0, |t| film(t) * (t - 20.0));
    assert!((v.lowest - cold).abs() < 0.02, "{} for {cold}", v.lowest);
    let heat = film(cold) * SECTION * (cold - 20.0);
    assert!((v.flows[1].heat / -heat - 1.0).abs() < 0.01);
}

/// A flat face sees nothing of itself: among faces that see each other it
/// gives off as much as to large surroundings.
#[test]
fn a_flat_face_that_could_see_others() {
    let radiate = |sees: usize| {
        let mut ws = heated();
        at_far_end(&mut ws, "ana_radiation");
        choose(&mut ws, "f_ana_sees", Sees::KEYS, sees);
        ws.ok();
        accepted(&ws);
        compute(&mut ws)
    };
    let (alone, among) = (radiate(0), radiate(1));
    assert_eq!(alone.quality.view_error, None);
    assert!(among.quality.view_error.is_some());
    let [a, b] = [&alone, &among].map(|v| v.flows[1].heat);
    assert!(a < 0.0 && (a / b - 1.0).abs() < 1e-3, "{a} and {b}");
}

/// The bar lies on one side of its own side face, so that can be a plane of
/// symmetry; the end still sees nothing of itself or its image.
#[test]
fn a_side_of_the_bar_as_a_plane_of_symmetry() {
    let radiate = |cut: bool| {
        let mut ws = heated();
        at_far_end(&mut ws, "ana_radiation");
        choose(&mut ws, "f_ana_sees", Sees::KEYS, 1);
        ws.ok();
        accepted(&ws);
        if cut {
            assert!(ws.run("ana_heat_symmetry"));
            click_at(&mut ws, DVec3::new(60.0, 0.0, 5.0), -DVec3::Y);
            ws.ok();
            accepted(&ws);
        }
        compute(&mut ws)
    };
    let (whole, half) = (radiate(false), radiate(true));
    let [a, b] = [&whole, &half].map(|v| v.flows[1].heat);
    assert!((a / b - 1.0).abs() < 1e-3, "{a} and {b}");
}

/// Two halves with nothing between them but light: grey plates.
#[test]
fn heat_crosses_a_gap_by_radiation() {
    let mut ws = analysis_of(Made::TwoBodies);
    case(&mut ws, "ana_case_heat", &[]);
    let [hot, cold] = [300.0, 20.0].map(|c| c + ZERO_CELSIUS);
    for (end, t) in [hot, cold].into_iter().enumerate() {
        put(
            &mut ws,
            "ana_fixed_temperature",
            end,
            &[("f_ana_degrees", t)],
        );
    }
    let c = ws.cx.doc.analysis().unwrap().connections[0].id;
    ws.click_empty();
    ws.click(crate::analysis::item(c), false);
    assert!(ws.run("ana_edit"));
    choose(&mut ws, "f_ana_heat_pass", HeatPass::KEYS, 3);
    ws.set_field("f_ana_gap_air", FieldValue::Bool(false));
    ws.set_field("f_ana_emissivity_first", FieldValue::Number(0.0));
    // Refused: the dialog stays.
    ws.ok();
    assert!(ws.active_id().is_some());
    for key in ["f_ana_emissivity_first", "f_ana_emissivity_second"] {
        ws.set_field(key, FieldValue::Number(0.1));
    }
    ws.ok();
    accepted(&ws);
    let v = compute(&mut ws);
    // So little that the steel is even on both sides within a kelvin.
    let want = 5.670_374e-8 * (hot.powi(4) - cold.powi(4)) / 19.0 * SECTION;
    let got = v.flows[0].heat;
    assert!((got / want - 1.0).abs() < 0.01, "{got} for {want}");
}

fn heating(end: f64) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    let run = [("f_ana_time_end", end), ("f_ana_time_accuracy", 1.0)];
    case(&mut ws, "ana_case_heat_time", &run);
    ws
}

fn stored(v: &HeatValues) -> f64 {
    v.quality.stored
}

/// Nothing leaves the bar: it keeps all the heat of a spot that runs along
/// the middle of its top.
#[test]
fn a_moving_heat_stays_in_the_bar() {
    let mut ws = heating(12.0);
    assert!(ws.run("ana_moving_heat"));
    // Without a way it cannot go.
    click_at(&mut ws, DVec3::new(60.0, 10.0, 10.0), DVec3::Z);
    assert!(ws
        .dialog()
        .unwrap()
        .iter()
        .any(|f| f.key == "f_ana_problem"));
    let lengths = [
        ("f_ana_spot_from_x", 20.0),
        ("f_ana_spot_from_y", 10.0),
        ("f_ana_spot_from_z", 10.0),
        ("f_ana_spot_to_x", 100.0),
        ("f_ana_spot_to_y", 10.0),
        ("f_ana_spot_to_z", 10.0),
        ("f_ana_spot_radius", 5.0),
    ];
    for (key, v) in lengths {
        ws.set_field(key, FieldValue::Length(v));
    }
    for (key, v) in [("f_ana_spot_power", 200.0), ("f_ana_spot_speed", 10.0)] {
        ws.set_field(key, FieldValue::Number(v));
    }
    ws.ok();
    accepted(&ws);
    let v = compute(&mut ws);
    // 80 mm at 10 mm/s.
    let all = 200.0 * 8.0;
    assert!((v.flows[0].heat / all - 1.0).abs() < 0.05, "{:?}", v.flows);
    assert!((stored(&v) / v.flows[0].heat - 1.0).abs() < 1e-3);
}

/// 100 W that rise in 10 s and are off again after 20 s: 1500 J.
#[test]
fn a_heat_flow_follows_its_table() {
    let mut ws = heating(30.0);
    at_far_end(&mut ws, "ana_heat_flow");
    ws.set_field_text("f_ana_table_power", "0 0; 10 100; 20 100; 20 0");
    ws.ok();
    accepted(&ws);
    let v = compute(&mut ws);
    assert!((v.flows[0].heat - 1500.0).abs() < 1.0, "{:?}", v.flows);
    assert!((stored(&v) - 1500.0).abs() < 2.0);
    // It comes back in the dialog, and a steady case has no such row.
    let a = ws.cx.doc.analysis().unwrap();
    let load = &a.study(ws.current_study().unwrap()).unwrap().loads[0];
    assert_eq!((load.what, load.over_time.len()), (Load::HeatFlow(0.0), 4));
    let mut steady = heated();
    at_far_end(&mut steady, "ana_heat_flow");
    let rows = steady.dialog().unwrap();
    assert!(rows.iter().all(|f| f.key != "f_ana_table_power"));
}

/// The current through the bar: the voltage is that of its resistance, and
/// the heat is voltage times current.
#[test]
fn a_current_warms_the_bar() {
    let amps = 200.0;
    let mut ws = heated();
    at_far_end(&mut ws, "ana_electric_current");
    ws.set_field("f_ana_amps", FieldValue::Number(amps));
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_voltage", 0, &[("f_ana_volts", 0.0)]);
    let v = compute(&mut ws);
    let e = v.electric.as_ref().expect("a current");
    let m = material(&ws).full_data();
    let ohm = |celsius: f64| {
        let own = m.resistivity_at(celsius + ZERO_CELSIUS).unwrap();
        own * LENGTH / (SECTION * 1e6)
    };
    let drop = e.terminals[0].voltage - e.terminals[1].voltage;
    let (low, high) = (ohm(v.lowest), ohm(v.highest));
    let between = |x: f64| x > 0.999 * low.min(high) && x < 1.001 * low.max(high);
    assert!(between(drop / amps), "{} of {low} to {high}", drop / amps);
    assert!((e.terminals[1].current + amps).abs() < 1e-6 * amps);
    assert!((e.power / (drop * amps) - 1.0).abs() < 1e-6);
    assert!((e.density / (amps / (SECTION * 1e6)) - 1.0).abs() < 0.01);
    // Results shows the voltage, and the numbers of the current.
    assert!(ws.run("ana_results"));
    assert_eq!(ws.list_rows("f_ana_terminals").len(), 2);
    assert!(!ws.field_text("f_ana_resistance").is_empty());
}

/// The current brings heat along from the end at which it goes in.
#[test]
fn a_leg_of_a_cooler_brings_heat_along() {
    let (amps, value) = (20.0, 200.0);
    let mut ws = heated();
    put(&mut ws, "ana_voltage", 0, &[("f_ana_volts", 0.0)]);
    let to = [("f_ana_degrees", 20.0 + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 1, &to);
    put(&mut ws, "ana_electric_current", 1, &[("f_ana_amps", amps)]);
    let plain = compute(&mut ws);
    put(
        &mut ws,
        "ana_seebeck_values",
        1,
        &[("f_ana_seebeck_value", value)],
    );
    let v = compute(&mut ws);
    // The end at which the current goes in takes up a T I.
    let more = v.flows[1].heat - plain.flows[1].heat;
    let want = 1e-6 * value * (20.0 + ZERO_CELSIUS) * amps;
    assert!((more / want - 1.0).abs() < 0.05, "{more} for {want}");
}

/// Ohm's law across the joint of two halves: the contact alone has 0.5 Ω·mm²
/// and so adds `R I / A` to the voltage, and `R I² / A` to the heat.
#[test]
fn a_contact_resists_the_current() {
    let (amps, own) = (200.0, 0.5);
    let mut ws = analysis_of(Made::TwoBodies);
    case(&mut ws, "ana_case_heat", &[]);
    let to = [("f_ana_degrees", 20.0 + ZERO_CELSIUS)];
    for end in 0..2 {
        put(&mut ws, "ana_fixed_temperature", end, &to);
    }
    put(&mut ws, "ana_electric_current", 1, &[("f_ana_amps", amps)]);
    put(&mut ws, "ana_voltage", 0, &[("f_ana_volts", 0.0)]);
    let perfect = compute(&mut ws).electric.expect("a current");
    let c = ws.cx.doc.analysis().unwrap().connections[0].id;
    ws.click_empty();
    ws.click(crate::analysis::item(c), false);
    assert!(ws.run("ana_edit"));
    ws.set_field("f_ana_contact_resistance", FieldValue::Number(own));
    ws.ok();
    accepted(&ws);
    let v = compute(&mut ws).electric.expect("a current");
    let more = own * amps / (SECTION * 1e6);
    let drop = v.terminals[0].voltage - perfect.terminals[0].voltage;
    // The joint warms the steel a little, which then resists more too.
    assert!((drop / more - 1.0).abs() < 0.05, "{drop} for {more}");
    let heat = v.power - perfect.power;
    assert!((heat / (more * amps) - 1.0).abs() < 0.05, "{heat}");
}

/// Two halves that rub: half of the heat goes to each cold end.
#[test]
fn friction_between_two_halves() {
    let heat = 10.0;
    let mut ws = analysis_of(Made::TwoBodies);
    case(&mut ws, "ana_case_heat", &[]);
    let to = [("f_ana_degrees", 20.0 + ZERO_CELSIUS)];
    for end in 0..2 {
        put(&mut ws, "ana_fixed_temperature", end, &to);
    }
    assert!(ws.run("ana_friction_heat"));
    click_at(&mut ws, DVec3::new(LENGTH / 2.0, 10.0, 5.0), DVec3::X);
    ws.set_field("f_ana_heat_rubbed", FieldValue::Number(heat));
    ws.ok();
    accepted(&ws);
    let v = compute(&mut ws);
    let through: Vec<f64> = v.flows.iter().map(|f| f.heat).collect();
    for (got, want) in through.iter().zip([-0.5 * heat, -0.5 * heat, heat]) {
        assert!((got - want).abs() < 1e-3 * heat, "{through:?}");
    }
    let middle = 0.5 * (v.lowest + v.highest) + ZERO_CELSIUS;
    let own = material(&ws).full_data();
    let own = own.conductivity_at(middle).unwrap()[0];
    let rise = 0.5 * heat * (LENGTH / 2000.0) / (own * SECTION);
    assert!(((v.highest - 20.0) / rise - 1.0).abs() < 0.01);
}
