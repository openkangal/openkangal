// SPDX-License-Identifier: AGPL-3.0-or-later
//! Running Gap study in the window (docs/design/running-gap.md): a shaft in a
//! housing, warmed by a study of heat.

use crate::analysis::{FormValues, Weight};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::bars::analyse_joined;
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{circle, pad};
use crate::common::studies::begin_study;
use crate::heat_tests::{case, material};
use crate::rings::{click_round, number, solved};
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const SHAFT: f64 = 20.0;
const OUTSIDE: f64 = 28.0;
const THICK: f64 = 8.0;
const HOT: f64 = 120.0;
const ROOM: f64 = 20.0;

/// A shaft and a housing `gap` away from it, two bodies of one part; `join`:
/// connected as if they touched.
fn drawn(gap: f64, join: bool) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(&mut ws, false, circle(DVec2::ZERO, SHAFT), THICK);
    ws.click_empty();
    assert!(ws.run("insert_body"));
    let both = |s: &mut Session| {
        circle(DVec2::ZERO, SHAFT + gap)(s);
        circle(DVec2::ZERO, OUTSIDE)(s);
    };
    pad(&mut ws, false, both, THICK);
    steel(&mut ws);
    analyse_joined(&mut ws, join);
    ws
}

/// The top of the shaft and that of the housing.
const TOPS: [f64; 2] = [0.5 * SHAFT, 0.5 * (SHAFT + OUTSIDE)];

fn at_temperature(ws: &mut Workspace, x: f64, celsius: f64) {
    assert!(ws.run("ana_fixed_temperature"));
    click_at(ws, DVec3::new(x, 0.0, THICK), DVec3::Z);
    number(ws, "f_ana_degrees", celsius + ZERO_CELSIUS);
    ws.ok();
    accepted(ws);
}

/// The shaft is hot and the housing is not; `schedule` of the turning.
fn run(gap: f64, schedule: Option<&str>) -> (Workspace, FormValues) {
    run_joined(gap, false, schedule)
}

fn run_joined(gap: f64, join: bool, schedule: Option<&str>) -> (Workspace, FormValues) {
    let mut ws = drawn(gap, join);
    case(&mut ws, "ana_case_heat", &[]);
    at_temperature(&mut ws, TOPS[0], HOT);
    at_temperature(&mut ws, TOPS[1], ROOM);

    assert!(begin_study(&mut ws, "ana_case_running_gap"));
    choose(&mut ws, "f_ana_feed_run_warmth", "Steady Heat.1");
    let moments = FieldValue::Integer {
        value: 3,
        min: 2,
        max: 200,
    };
    ws.set_field("f_ana_gap_moments", moments);
    ws.set_field("f_ana_gap_wanted", FieldValue::Length(0.02));
    ws.ok();
    accepted(&ws);

    assert!(ws.run("ana_gap_turning"));
    click_round(&mut ws, SHAFT);
    match schedule {
        Some(rows) => {
            ws.set_field("f_ana_wall_over_time", FieldValue::Bool(true));
            ws.set_field_text("f_ana_gap_rows", rows);
        }
        None => number(&mut ws, "f_ana_gap_speed", 0.0),
    }
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_gap_standing"));
    click_round(&mut ws, SHAFT + gap);
    ws.ok();
    accepted(&ws);
    // So soft that both can grow, and stiff enough that the turning does not
    // carry off a disc whose mesh is a hair out of balance.
    for x in TOPS {
        assert!(ws.run("ana_elastic"));
        click_at(&mut ws, DVec3::X * x, -DVec3::Z);
        number(&mut ws, "f_ana_stiff_across", 10.0);
        number(&mut ws, "f_ana_stiff_along", 10.0);
        ws.ok();
        accepted(&ws);
    }
    let v = solved(&mut ws);
    (ws, v)
}

fn grows(ws: &Workspace) -> f64 {
    let data = material(ws).full_data();
    let [hot, room] = [HOT, ROOM].map(|c| c + ZERO_CELSIUS);
    data.thermal_strain_at(hot, room).unwrap()[0] * SHAFT
}

#[test]
fn a_hot_shaft_closes_its_gap() {
    let (ws, v) = run(0.1, None);
    let want = 0.1 - grows(&ws);
    let got = v.numbers["smallest"][0];
    assert!((got - want).abs() < 5e-4, "{got} for {want}");
    assert!((v.numbers["drawn"][0] - 0.1).abs() < 1e-6);
    assert_eq!(v.said[0].weight, Weight::Good);
    assert_eq!(v.tables["moments"].len(), 1);
}

#[test]
fn a_gap_too_narrow_rubs() {
    let (ws, v) = run(0.01, None);
    let want = 0.01 - grows(&ws);
    assert!(want < 0.0 && (v.numbers["smallest"][0] - want).abs() < 5e-4);
    assert_eq!(v.said[0].weight, Weight::Critical);
}

/// A new analysis connects bodies this near to each other. The study leaves
/// that out: held together, the sides could not come closer. Some warmth now
/// goes across, so the shaft grows less than it would alone and the housing too: they
/// come 0.0203 mm nearer in a model of rings reckoned apart. The one element over the
/// housing leaves three nodes of the bore on their chords, up to 1.2 mm inside.
#[test]
fn a_connection_across_the_gap_does_not_hold_it() {
    let (ws, v) = run_joined(0.01, true, None);
    assert_eq!(ws.cx.doc.analysis().unwrap().connections.len(), 1);
    let got = v.numbers["smallest"][0];
    assert!(0.01 - got < grows(&ws), "{got}");
    assert!((got - (0.01 - 0.0203)).abs() < 1e-3, "{got}");
    let drawn = v.numbers["drawn"][0];
    assert!((drawn - 0.01).abs() < 1e-6, "{drawn}");
}

/// Turning takes a little more of it, and more the faster it goes.
#[test]
fn a_faster_run_leaves_less() {
    let (_, v) = run(0.1, Some("0 0 1; 10 0 1; 10 60000 1"));
    let gap = &v.charts["gap"][0].1;
    // At 0, 5 and 10 s, and at 10 s on both sides of the jump.
    assert_eq!(gap.len(), 4);
    assert!((gap[0][1] - gap[2][1]).abs() < 1e-9);
    let taken = gap[2][1] - gap[3][1];
    // The outside of a full disc: rho w² r³ (1 - nu) / (4 E).
    let turn = 60_000.0 * std::f64::consts::PI / 30.0;
    let want = 7.85e-9 * turn * turn * SHAFT.powi(3) * 0.7 / (4.0 * 210_000.0);
    assert!((taken / want - 1.0).abs() < 0.05, "{taken} for {want}");
    assert_eq!(v.numbers["smallest_at"][0], 10.0);
}
