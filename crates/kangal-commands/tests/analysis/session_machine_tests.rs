// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electric Machine study in the window (docs/design/machines.md): a round
//! magnet on a shaft, six wires in the gap and a smooth ring of iron.

use crate::analysis::{FormCell, FormValues};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::products::{circle, pad};
use crate::common::studies::begin_study;
use crate::flow_tests::choose as choose_one;
use crate::magnetic_tests::solved;
use crate::material::{apply, builtin, Target};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_3, SQRT_2, TAU};

const HIGH: f64 = 30.0;
const WIRES: f64 = 14.5;
const CURRENT: f64 = 8.0;
const TURNS: f64 = 25.0;
/// Round to the left: +A, -C, +B, -A, +C, -B.
const PHASES: [(usize, usize); 6] = [(0, 0), (2, 1), (1, 0), (0, 1), (2, 0), (1, 1)];

fn wire(i: usize) -> DVec2 {
    WIRES * DVec2::from_angle(FRAC_PI_3 * i as f64)
}

/// Circles that are drawn together, and a material.
type Drawn = (Vec<(DVec2, f64)>, &'static str);

fn motor() -> Workspace {
    let mut bodies: Vec<Drawn> = vec![
        (vec![(DVec2::ZERO, 5.0)], "Electrical steel M270-35A"),
        (
            vec![(DVec2::ZERO, 5.0), (DVec2::ZERO, 12.0)],
            "Magnet NdFeB N42",
        ),
        (
            vec![(DVec2::ZERO, 17.0), (DVec2::ZERO, 24.0)],
            "Electrical steel M270-35A",
        ),
    ];
    bodies.extend((0..6).map(|i| (vec![(wire(i), 2.0)], "Copper Cu-ETP")));
    built(&bodies)
}

/// Every body with its material.
fn built(bodies: &[Drawn]) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    for (i, (circles, material)) in bodies.iter().enumerate() {
        if i > 0 {
            ws.click_empty();
            assert!(ws.run("insert_body"));
        }
        let draw = |s: &mut crate::session::Session| {
            for (c, r) in circles {
                circle(*c, *r)(s);
            }
        };
        pad(&mut ws, false, draw, HIGH);
        let body = ws.cx.build.shapes.last().unwrap().feature;
        let own = builtin(material).unwrap();
        apply(&mut ws.cx.doc, &[Target::Body(body)], Some(&own));
    }
    assert!(ws.run("new_analysis"));
    // Nothing is glued to the rotor.
    ws.set_field("f_ana_join", FieldValue::Bool(false));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    ws
}

fn whole(ws: &mut Workspace, key: &'static str, value: i64) {
    let (min, max) = (1, 1000);
    ws.set_field(key, FieldValue::Integer { value, min, max });
}

fn study(ws: &mut Workspace) {
    assert!(ws.disabled_reason("ana_machine_phase").is_some());
    assert!(begin_study(ws, "ana_case_machine"));
    whole(ws, "f_ana_machine_pairs", 1);
    ws.set_field("f_ana_machine_current", FieldValue::Number(CURRENT));
    ws.set_field("f_ana_machine_speed", FieldValue::Number(3000.0));
    whole(ws, "f_ana_machine_steps", 12);
    ws.ok();
    accepted(ws);
}

fn phases(ws: &mut Workspace) {
    for (i, (phase, way)) in PHASES.into_iter().enumerate() {
        assert!(ws.run("ana_machine_phase"));
        click_at(ws, wire(i).extend(HIGH), DVec3::Z);
        choose_one(ws, "f_ana_machine_phase", phase);
        choose_one(ws, "f_ana_machine_way", way);
        ws.set_field("f_ana_machine_turns", FieldValue::Number(TURNS));
        ws.ok();
        accepted(ws);
    }
}

fn number(v: &FormValues, id: &str) -> f64 {
    v.numbers.get(id).unwrap_or_else(|| panic!("no {id}"))[0]
}

#[test]
fn a_motor_with_a_round_magnet_gives_the_torque_of_its_flux() {
    let mut ws = motor();
    study(&mut ws);
    phases(&mut ws);
    let v = solved(&mut ws);
    // Nothing but the magnet pulls: T = 3/2 p Ψ I, in mWb and A.
    let (torque, linkage) = (number(&v, "torque"), number(&v, "linkage"));
    let known = 1.5 * 1e-3 * linkage * SQRT_2 * CURRENT;
    assert!((torque / known - 1.0).abs() < 0.01, "{torque} {known}");
    let voltage = TAU * 50.0 * 1e-3 * linkage * 1.5_f64.sqrt();
    let back = number(&v, "back_voltage");
    assert!((back / voltage - 1.0).abs() < 1e-6, "{back} {voltage}");
    let used = number(&v, "efficiency");
    assert!(used > 20.0 && used < 100.0, "{used}");
    let losses = &v.tables["losses"];
    assert_eq!(losses.len(), 3);
    let sum: f64 = losses
        .iter()
        .map(|r| match r[1] {
            FormCell::Number(w) => w,
            FormCell::Text(_) => 0.0,
        })
        .sum();
    assert!((sum / number(&v, "heat") - 1.0).abs() < 1e-9);

    assert!(ws.run("ana_results"));
    assert!(ws.preview.is_some());
    ws.cancel();
    // Its heat can go on into a study of heat.
    assert!(begin_study(&mut ws, "ana_case_heat"));
    assert_eq!(ws.list_rows("f_ana_feed_losses").len(), 2);
    ws.cancel();
}

#[test]
fn wires_without_a_phase_in_a_smooth_gap_are_refused_in_words() {
    let mut ws = motor();
    study(&mut ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    let why = ws.error.clone().map(|e| format!("{e:?}"));
    let failed = ws.analysis_status() != Some(crate::analysis_state::Status::UpToDate);
    assert!(failed, "{why:?}");
}

/// Eight bars round a rotor of iron, in the turning field of six wires.
#[test]
fn a_cage_motor_starts_and_loses_what_it_slips() {
    let bar = |i: usize| 11.2 * DVec2::from_angle(TAU / 8.0 * i as f64);
    let steel = "Electrical steel M270-35A";
    let mut bodies: Vec<Drawn> = vec![
        (vec![(DVec2::ZERO, 10.0)], steel),
        (vec![(DVec2::ZERO, 17.0), (DVec2::ZERO, 24.0)], steel),
    ];
    bodies.extend((0..8).map(|i| (vec![(bar(i), 1.0)], "Copper Cu-ETP")));
    bodies.extend((0..6).map(|i| (vec![(wire(i), 2.0)], "Copper Cu-ETP")));
    let mut ws = built(&bodies);
    assert!(begin_study(&mut ws, "ana_case_cage"));
    whole(&mut ws, "f_ana_machine_pairs", 1);
    ws.set_field("f_ana_cage_voltage", FieldValue::Number(2.0));
    ws.set_field("f_ana_machine_speed", FieldValue::Number(2700.0));
    ws.ok();
    accepted(&ws);
    phases(&mut ws);
    let v = solved(&mut ws);
    let turning = TAU * 50.0;
    let (torque, cage) = (number(&v, "torque"), number(&v, "cage"));
    assert!(torque > 0.0 && number(&v, "start_torque") > 0.0);
    // Of what passes the gap the slip, a tenth, becomes heat in the cage.
    assert!(
        (cage / (0.1 * torque * turning) - 1.0).abs() < 1e-2,
        "{cage}"
    );
    assert!((number(&v, "slip") - 10.0).abs() < 1e-6);
    assert_eq!(v.tables["speeds"].len(), 13);
    // From running idle to standing still. The current says little here: with one thin wire
    // and a gap of 7 mm the resistance of the winding is more than what the field holds
    // back, so the current hardly changes. But what the cage takes is work.
    let factor = |row: usize| match v.tables["speeds"][row][4] {
        FormCell::Number(n) => n,
        _ => panic!("a number"),
    };
    let (idle, still) = (factor(0), factor(12));
    assert!(still > idle, "{still} for {idle}");
    assert_eq!(v.charts["torque"][0].1.len(), 13);

    // Faster than its field it is no motor.
    crate::bladed_wheel_tests::change(&mut ws, "f_ana_machine_speed", FieldValue::Number(3100.0));
    assert!(ws.run("ana_compute"));
    ws.ok();
    let status = ws.analysis_status();
    assert_ne!(status, Some(crate::analysis_state::Status::UpToDate));
}
