// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bearings by calculation in the window (docs/design/bearings.md): a size of
//! the parts library, and what goes on into a rotor and into a study of heat.

use crate::analysis::{FormValues, Values, SPEEDS};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, Made};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::heat_tests;
use crate::rotor_tests::{
    click_seat, notes_of_results, shaft, solution_of, MIDDLE, SEAT, STIFFNESS,
};
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use std::f64::consts::PI;

const SIZE: &str = "6204 ";
const CASE: &str = "Rolling Bearing.1";

fn computed(ws: &mut Workspace) -> FormValues {
    match solution_of(ws).values {
        Values::Form(v) => v,
        other => panic!("{other:?}"),
    }
}

fn rolling(ws: &mut Workspace) {
    assert!(begin_study(ws, "ana_case_rolling"));
    choose(ws, "f_ana_bearing_library", SIZE);
    ws.set_field("f_ana_bearing_radial", FieldValue::Number(500.0));
    ws.ok();
    accepted(ws);
}

fn has_row(ws: &mut Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

/// The size of the list fills in the balls; what comes out is what the
/// balls give, over the speed.
#[test]
fn a_bearing_of_the_library_is_computed_without_a_body() {
    let mut ws = shaft();
    rolling(&mut ws);
    let v = computed(&mut ws);
    // Eight balls, as a 6204 has.
    assert_eq!(v.tables["balls"].len(), 8);
    let number = |id: &str| v.numbers[id][0];
    // Its rating is near those of catalogues, 13.5 kN.
    assert!((number("dynamic") / 13_500.0 - 1.0).abs() < 0.15);
    assert!(number("stiffness") > 1e4 && number("heat") > 0.0);
    let speeds = &v.tables[SPEEDS];
    assert!(speeds.len() >= 60 && speeds[0].len() == 9);
    assert!(v.charts["stiffness"].iter().all(|l| !l.1.is_empty()));
    // The basic life falls with the speed.
    let lives = &v.charts["lives"][0].1;
    assert!(lives[0][1] > lives[lives.len() - 1][1]);
    // It is numbers and tables alone: no picture is missed, and its card says two.
    assert!(notes_of_results(&mut ws).is_empty());
    let id = ws.current_study().unwrap();
    let cards = ws.study_map().cards;
    let own = cards.iter().find(|c| c.id == id).unwrap();
    assert_eq!(own.figures.len(), 2, "{:?}", own.figures);
    // Another load puts it out of date.
    let study = ws.current_study().unwrap();
    assert!(ws.edit_study(study));
    ws.set_field("f_ana_bearing_radial", FieldValue::Number(900.0));
    ws.ok();
    accepted(&ws);
    assert!(matches!(
        ws.analysis_status(),
        Some(Status::OutOfDate { .. })
    ));
}

/// The shaft of the rotor tests in two calculated bearings, softly held with
/// the stiffness there, and the stiffness of both together.
pub(super) fn rotor_on_bearings() -> (Workspace, f64) {
    let mut ws = shaft();
    rolling(&mut ws);
    assert!(ws.run("ana_bearing_support"));
    ws.set_field("f_ana_support_stiffness", FieldValue::Number(STIFFNESS));
    ws.set_field("f_ana_support_film", FieldValue::Bool(false));
    ws.ok();
    accepted(&ws);
    let k = computed(&mut ws).numbers["stiffness"][0];
    assert!(k < STIFFNESS && k > 0.95 * STIFFNESS, "{k}");
    assert!(begin_study(&mut ws, "ana_case_rotor"));
    ws.ok();
    accepted(&ws);
    let whole = MIDDLE[1] + 2.0 * SEAT[1];
    for z in [0.5 * SEAT[1], whole - 0.5 * SEAT[1]] {
        assert!(ws.run("ana_shaft_bearing"));
        click_seat(&mut ws, z);
        assert!(has_row(&mut ws, "f_ana_bearing_stiffness"));
        choose(&mut ws, "f_ana_feed_bearing", CASE);
        assert!(!has_row(&mut ws, "f_ana_bearing_stiffness"));
        assert!(has_row(&mut ws, "f_ana_bearing_damping"));
        ws.ok();
        accepted(&ws);
    }
    (ws, k)
}

/// The speed (1/min) at which that shaft bounces on two springs of `k`.
pub(super) fn bouncing(k: f64) -> f64 {
    let volume = PI * (2.0 * SEAT[0].powi(2) * SEAT[1] + MIDDLE[0].powi(2) * MIDDLE[1]);
    (2.0 * k / (7.85e-9 * volume)).sqrt() * 30.0 / PI
}

/// In a soft support of the stiffness of the rotor tests the shaft bounces as
/// there; what is typed does not count any more.
#[test]
fn a_rotor_stands_on_calculated_bearings() {
    let (mut ws, k) = rotor_on_bearings();
    // One wire on the map for both.
    let map = ws.study_map();
    let rotor = ws.current_study().unwrap();
    assert_eq!(
        map.wires
            .iter()
            .filter(|w| w.name == "Stiffness" && w.to == rotor)
            .count(),
        1
    );
    let v = solution_of(&mut ws).as_rotor().unwrap().clone();
    let want = bouncing(k);
    let got = v.first().unwrap();
    assert!((got / want - 1.0).abs() < 0.015, "{got} for {want}");
}

/// Half of the heat of the bearing goes through one end of the bar.
#[test]
fn the_heat_of_a_bearing_goes_into_a_heat_flow() {
    let mut ws = analysis_of(Made::OneBody);
    rolling(&mut ws);
    let heat = computed(&mut ws).numbers["heat"][0];
    heat_tests::case(&mut ws, "ana_case_heat", &[]);
    heat_tests::put(&mut ws, "ana_fixed_temperature", 0, &[]);
    assert!(ws.run("ana_heat_flow"));
    let (at, out) = heat_tests::ENDS[1];
    click_at(&mut ws, at, out);
    choose(&mut ws, "f_ana_feed_bearing", CASE);
    ws.set_field("f_ana_given_share", FieldValue::Number(0.5));
    ws.ok();
    accepted(&ws);
    let v = heat_tests::compute(&mut ws);
    let through = v.flows.iter().map(|f| f.heat.abs()).fold(0.0, f64::max);
    assert!(
        (through / (0.5 * heat) - 1.0).abs() < 0.01,
        "{through} of {heat}"
    );
}

/// Half as wide as thick, 916 N hold the shaft 0.6 of the gap off the middle:
/// the closed formulas, which would promise 1193 N there, are refused.
#[test]
fn a_plain_bearing_floats_on_its_whole_film() {
    let mut ws = shaft();
    assert!(begin_study(&mut ws, "ana_case_plain_bearing"));
    for (key, v) in [
        ("f_ana_plain_diameter", 50.0),
        ("f_ana_plain_width", 25.0),
        ("f_ana_plain_gap", 0.05),
        ("f_ana_plain_viscosity", 20.0),
        ("f_ana_plain_load", 915.96),
        ("f_ana_plain_inlet_long", 1.0),
        // 300 rad/s.
        ("f_ana_bearing_running", 300.0 * 30.0 / PI),
        ("f_ana_bearing_most", 300.0 * 30.0 / PI),
        ("f_ana_bearing_steps", 4.0),
    ] {
        assert!(has_row(&mut ws, key), "{key}");
        ws.set_field(key, FieldValue::Number(v));
    }
    // Angles and warm oil are asked for only where they count.
    assert!(!has_row(&mut ws, "f_ana_plain_inlet_at"));
    assert!(!has_row(&mut ws, "f_ana_plain_oil_cold"));
    ws.ok();
    accepted(&ws);
    let v = computed(&mut ws);
    let reach = v.numbers["reach"][0];
    assert!((reach - 0.6).abs() < 0.006, "{reach}");
    assert!((v.numbers["pressure"][0] - 2.03).abs() < 0.06);
    assert_eq!(v.charts["pressure"][0].1.len(), 96);
    let study = ws.current_study().unwrap();
    assert!(ws.edit_study(study));
    choose(&mut ws, "f_ana_plain_by", "Closed formulas");
    assert!(!has_row(&mut ws, "f_ana_plain_inlet"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
}
