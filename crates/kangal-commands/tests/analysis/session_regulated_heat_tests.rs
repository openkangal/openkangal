// SPDX-License-Identifier: AGPL-3.0-or-later
//! Regulated Heat, Wall Layers, Film by Temperature, Channel Stream and Rubbing
//! Faces in the window (docs/design/heat.md), joints with a paste or pressed
//! together, and runs that end by themselves.

use crate::analysis::{HeatPass, HeatValues};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::bars::{analysis_of, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::heat_tests::{case, compute, far_side, material, put, ENDS, SECTION};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec3;

const ROOM: f64 = 20.0;
const HOT: f64 = 100.0;

fn choose(ws: &mut Workspace, key: &str, selected: usize) {
    let fields = ws.dialog().unwrap();
    let field = fields.iter().find(|f| f.key == key);
    let Some(FieldValue::Choice { options, .. }) = field.map(|f| f.value.clone()) else {
        panic!("{key} is no choice");
    };
    ws.set_field(key, FieldValue::Choice { options, selected });
}

fn numbers(ws: &mut Workspace, values: &[(&str, f64)]) {
    for (key, value) in values {
        ws.set_field(key, FieldValue::Number(*value));
    }
}

/// One end of the bar at 100 °C in a steady study of heat.
fn heated(made: Made) -> Workspace {
    let mut ws = analysis_of(made);
    case(&mut ws, "ana_case_heat", &[]);
    let to = [("f_ana_degrees", HOT + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 0, &to);
    ws
}

fn cooled_end(ws: &mut Workspace, film: f64) {
    let to = [("f_ana_film", film), ("f_ana_around", ROOM + ZERO_CELSIUS)];
    put(ws, "ana_convection", 1, &to);
}

fn notes(ws: &Workspace) -> Vec<String> {
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    study.solution.as_ref().unwrap().notes.clone()
}

fn lowest(v: &HeatValues) -> f64 {
    v.moments.last().map_or(v.lowest, |m| m.lowest)
}

/// Lining on the cooled end: the film and the resistance one after the other.
#[test]
fn layers_hold_heat_back() {
    let mut ws = heated(Made::OneBody);
    cooled_end(&mut ws, 500.0);
    assert_eq!(ws.disabled_reason("ana_wall_layers"), None);
    assert!(ws.run("ana_wall_layers"));
    click_at(&mut ws, ENDS[1].0, ENDS[1].1);
    ws.set_field_text("f_ana_layers_rows", "0.2 0.2 1200 1500; 1 10 7800 460");
    ws.ok();
    accepted(&ws);
    let v = compute(&mut ws);
    let whole = 1.0 / (1.0 / 500.0 + 0.2e-3 / 0.2 + 1e-3 / 10.0);
    let cold = far_side(&material(&ws), HOT, ROOM, |t| whole * (t - ROOM));
    assert!((v.lowest - cold).abs() < 0.05, "{} for {cold}", v.lowest);
    let said = notes(&ws);
    assert!(
        said.iter().any(|n| n.contains("its outside is at")),
        "{said:?}"
    );
}

#[test]
fn a_film_follows_the_wall() {
    let mut ws = heated(Made::OneBody);
    assert!(ws.run("ana_film_by_temperature"));
    click_at(&mut ws, ENDS[1].0, ENDS[1].1);
    ws.ok();
    assert!(ws.active_id().is_some(), "no table yet");
    // 2 W/(m²·K) more for each K above the room.
    ws.set_field_text("f_ana_film_rows", "293.15 100; 393.15 300");
    ws.ok();
    accepted(&ws);
    let v = compute(&mut ws);
    let film = |t: f64| 100.0 + 2.0 * (t - ROOM);
    let cold = far_side(&material(&ws), HOT, ROOM, |t| film(t) * (t - ROOM));
    assert!((v.lowest - cold).abs() < 0.05, "{} for {cold}", v.lowest);
}

/// A heater of 20 W in a bar that loses at one end: the thermostat holds the
/// middle between its limits, and over time it swings between them.
#[test]
fn a_thermostat_holds_the_bar() {
    let film = 1000.0;
    for time in [false, true] {
        let mut ws = analysis_of(Made::OneBody);
        match time {
            true => {
                let run = [("f_ana_time_end", 2000.0), ("f_ana_time_accuracy", 0.05)];
                case(&mut ws, "ana_case_heat_time", &run);
            }
            false => case(&mut ws, "ana_case_heat", &[]),
        }
        cooled_end(&mut ws, film);
        assert!(ws.run("ana_regulated_heat"));
        numbers(&mut ws, &[("f_ana_reg_power", 20.0)]);
        numbers(
            &mut ws,
            &[
                ("f_ana_reg_low", 58.0 + ZERO_CELSIUS),
                ("f_ana_reg_high", 62.0 + ZERO_CELSIUS),
            ],
        );
        ws.ok();
        accepted(&ws);
        let v = compute(&mut ws);
        let said = notes(&ws).join("; ");
        if time {
            assert!(said.contains("switched"), "{said}");
            let last = v.moments.last().unwrap().highest;
            assert!((57.9..62.1).contains(&last), "{last}");
        } else {
            assert!((v.highest - 60.0).abs() < 0.01, "{}", v.highest);
            assert!(said.contains("% of the time"), "{said}");
        }
        assert!(lowest(&v) < v.highest);
    }
}

#[test]
fn what_cannot_be_regulated_says_why() {
    let mut ws = analysis_of(Made::OneBody);
    case(&mut ws, "ana_case_heat", &[]);
    cooled_end(&mut ws, 500.0);
    assert!(ws.run("ana_regulated_heat"));
    choose(&mut ws, "f_ana_reg_feels", 3);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    let failed = ws.cx.analysis.failed.values().map(|f| f.1.clone());
    let failed = failed.collect::<Vec<_>>().join("; ");
    assert!(failed.contains("each place"), "{failed}");
}

/// Two halves with a paste, then bare and pressed: the temperature jumps by
/// the heat over the conductance.
#[test]
fn joints_with_a_paste_and_pressed_ones() {
    let heat = 2.0;
    let mut ws = analysis_of(Made::TwoBodies);
    case(&mut ws, "ana_case_heat", &[]);
    let to = [("f_ana_degrees", ROOM + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 0, &to);
    put(&mut ws, "ana_heat_flow", 1, &[("f_ana_heat_flow", heat)]);
    let perfect = compute(&mut ws);
    let c = ws.cx.doc.analysis().unwrap().connections[0].id;
    let mut with = |pass: usize, values: &[(&str, f64)]| {
        ws.click_empty();
        ws.click(crate::analysis::item(c), false);
        assert!(ws.run("ana_edit"));
        let options = HeatPass::KEYS;
        let selected = pass;
        ws.set_field("f_ana_heat_pass", FieldValue::Choice { options, selected });
        numbers(&mut ws, values);
        ws.ok();
        accepted(&ws);
        compute(&mut ws).highest - perfect.highest
    };
    // 0.1 mm of 1 W/(m·K).
    let jump = heat / (1e4 * SECTION);
    let got = with(4, &[]);
    assert!((got / jump - 1.0).abs() < 5e-3, "{got} for {jump}");
    // Pressed harder it is the better joint.
    let light = with(5, &[]);
    let hard = with(5, &[("f_ana_pressed_pressure", 10.0)]);
    assert!(hard > 0.0 && hard < 0.5 * light, "{hard} and {light}");
}

/// The rubbing halves make friction times pressing times speed.
#[test]
fn faces_that_rub_make_heat() {
    let mut ws = analysis_of(Made::TwoBodies);
    case(&mut ws, "ana_case_heat", &[]);
    let to = [("f_ana_degrees", ROOM + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 0, &to);
    assert!(ws.run("ana_rubbing_faces"));
    click_at(&mut ws, DVec3::new(0.5 * LENGTH, 10.0, 5.0), DVec3::X);
    numbers(
        &mut ws,
        &[
            ("f_ana_rub_friction", 0.3),
            ("f_ana_rub_pressing", 0.5),
            ("f_ana_rub_speed", 0.2),
        ],
    );
    ws.ok();
    accepted(&ws);
    let v = compute(&mut ws);
    // 0.03 W/mm².
    let made = 0.3 * 0.5e6 * 0.2 * SECTION;
    let got = v.flows[1].heat;
    assert!((got / made - 1.0).abs() < 1e-3, "{got} for {made}");
}

/// The study over time with these rows set; it starts at 20 °C.
fn long_run(set: &[(&str, FieldValue)]) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_heat_time"));
    let time = [("f_ana_time_end", 1e6), ("f_ana_time_accuracy", 0.1)];
    numbers(&mut ws, &time);
    for (key, value) in set {
        ws.set_field(key, value.clone());
    }
    ws.ok();
    accepted(&ws);
    ws
}

#[test]
fn a_run_ends_when_nothing_changes() {
    let mut ws = long_run(&[("f_ana_time_settles", FieldValue::Bool(true))]);
    let to = [("f_ana_degrees", HOT + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 0, &to);
    let v = compute(&mut ws);
    let last = v.moments.last().unwrap();
    assert!(last.time < 1e5 && last.lowest > HOT - 1.0, "{last:?}");
    let said = notes(&ws).join("; ");
    assert!(said.contains("nothing changes much"), "{said}");
}

#[test]
fn a_run_ends_at_a_temperature() {
    let mut ws = long_run(&[
        ("f_ana_time_until", FieldValue::Bool(true)),
        (
            "f_ana_time_until_at",
            FieldValue::Number(60.0 + ZERO_CELSIUS),
        ),
    ]);
    put(&mut ws, "ana_heat_flow", 0, &[("f_ana_heat_flow", 5.0)]);
    let v = compute(&mut ws);
    let last = v.moments.last().unwrap();
    assert!((last.highest - 60.0).abs() < 0.1, "{last:?}");
    let said = notes(&ws).join("; ");
    assert!(said.contains("reached 60.0"), "{said}");
}
