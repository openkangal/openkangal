// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unbalance Response study in the window (docs/design/unbalance-case.md) on the short
//! shaft of the rotor tests: stiff against its two equal bearings, it swings
//! like one mass on a spring with a damper.

use crate::analysis::{FormCell, FormValues, Values};
use crate::analysis_state::Status;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::rotor_tests::{click_seat, shaft, solution_of, MIDDLE, SEAT, STIFFNESS};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use std::f64::consts::PI;

/// N·s/mm of each bearing.
const DAMPING: f64 = 0.1;
/// g·mm.
const AMOUNT: f64 = 50.0;

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

/// Runs at `speed` 1/min with the unbalance in the middle.
fn swinging(speed: f64) -> FormValues {
    values(&mut set_up(speed, &[]))
}

fn values(ws: &mut Workspace) -> FormValues {
    match solution_of(ws).values {
        Values::Form(v) => v,
        other => panic!("{other:?}"),
    }
}

fn set_up(speed: f64, more: &[(&'static str, FieldValue)]) -> Workspace {
    unbalanced(speed, more, AMOUNT)
}

/// At 1000 1/min with so many g·mm.
pub(super) fn set_up_with(amount: f64) -> Workspace {
    unbalanced(1000.0, &[], amount)
}

fn unbalanced(speed: f64, more: &[(&'static str, FieldValue)], amount: f64) -> Workspace {
    let mut ws = shaft();
    assert!(ws.disabled_reason("ana_unbalance").is_some());
    assert!(begin_study(&mut ws, "ana_case_unbalance"));
    number(&mut ws, "f_ana_unbalance_running", speed);
    for (key, value) in more {
        ws.set_field(key, *value);
    }
    ws.ok();
    accepted(&ws);
    let whole = MIDDLE[1] + 2.0 * SEAT[1];
    for z in [0.5 * SEAT[1], whole - 0.5 * SEAT[1]] {
        assert!(ws.run("ana_shaft_bearing"));
        click_seat(&mut ws, z);
        number(&mut ws, "f_ana_bearing_stiffness", STIFFNESS);
        number(&mut ws, "f_ana_bearing_damping", DAMPING);
        ws.ok();
        accepted(&ws);
    }
    assert!(ws.run("ana_unbalance"));
    click_seat(&mut ws, 0.5 * whole);
    number(&mut ws, "f_ana_unbalance_amount", amount);
    ws.ok();
    accepted(&ws);
    ws
}

/// Mass off the axis on two springs `k` with dampers `c`.
#[test]
fn a_stiff_shaft_swings_as_one_mass() {
    let volume: f64 = PI * (2.0 * SEAT[0].powi(2) * SEAT[1] + MIDDLE[0].powi(2) * MIDDLE[1]);
    let mass = 7.85e-9 * volume;
    let own = (2.0 * STIFFNESS / mass).sqrt();
    let ratio = 2.0 * DAMPING / (2.0 * mass * own);
    let offset = AMOUNT * 1e-6 / mass;
    let swing = |r: f64| {
        let left = (1.0 - r * r).hypot(2.0 * ratio * r);
        offset * r * r / left
    };
    // Half as fast as the critical speed.
    let v = swinging(0.5 * own * 30.0 / PI);
    let near = |id: &str, want: f64, within: f64| {
        let got = v.numbers[id][0];
        assert!((got / want - 1.0).abs() < within, "{id}: {got} for {want}");
    };
    near("mass", 1000.0 * mass, 1e-3);
    near("running_swing", swing(0.5), 0.02);
    let carried = STIFFNESS.hypot(DAMPING * 0.5 * own) * swing(0.5);
    near("running_force", carried, 0.02);
    // The peak of the curve lies a little above the critical speed.
    let peak = (1.0 - 2.0 * ratio * ratio).sqrt().recip();
    near("worst_speed", peak * own * 30.0 / PI, 0.01);
    near("worst_swing", swing(peak), 0.03);
    assert_eq!(v.tables["bearings"].len(), 2);
    assert!(matches!(&v.tables["bearings"][0][0], FormCell::Text(t) if t == "Shaft Bearing.1"));
    assert_eq!(v.charts["swing"].len(), 3, "two bearings and the unbalance");
}

/// The critical speed of that shaft, 1/min.
fn critical() -> f64 {
    let volume: f64 = PI * (2.0 * SEAT[0].powi(2) * SEAT[1] + MIDDLE[0].powi(2) * MIDDLE[1]);
    (2.0 * STIFFNESS / (7.85e-9 * volume)).sqrt() * 30.0 / PI
}

/// From rest to twice the critical speed in `seconds`.
fn run_up(seconds: f64) -> [(&'static str, FieldValue); 4] {
    let options = &[
        "ana_unbalance_standing",
        "ana_unbalance_even",
        "ana_unbalance_table",
    ];
    let even = FieldValue::Choice {
        options,
        selected: 1,
    };
    [
        ("f_ana_unbalance_passes", even),
        ("f_ana_unbalance_from", FieldValue::Number(0.0)),
        ("f_ana_unbalance_to", FieldValue::Number(2.0 * critical())),
        ("f_ana_unbalance_seconds", FieldValue::Number(seconds)),
    ]
}

/// A slow way through the critical speed swings as high as the held speed,
/// a quick one has no time to, and later than there (F. M. Lewis, 1932).
#[test]
fn a_quick_way_through_the_critical_speed_swings_less() {
    let run = |seconds: f64| {
        let v = values(&mut set_up(critical(), &run_up(seconds)));
        assert_eq!(v.tables["run"].len(), 2);
        assert_eq!(v.tables["speeds"].len(), 3, "the way is the last picture");
        assert_eq!(v.charts["run_swing"][0].1.len(), 400);
        let number = |id: &str| v.numbers[id][0];
        let part = number("run_swing") / number("worst_swing");
        (part, number("run_at") / critical())
    };
    let (slow, _) = run(1.0);
    assert!((0.97..1.05).contains(&slow), "{slow}");
    // One mass followed by itself: 0.86 of it, at 1.5 times the critical speed.
    let (quick, at) = run(0.02);
    assert!((0.80..0.92).contains(&quick) && at > 1.3, "{quick} at {at}");
}

/// A long blow on the running shaft bends it as the force at rest would, and
/// it is refused where no time goes by.
#[test]
fn a_blow_needs_a_time_to_act_at() {
    let hit = |ws: &mut Workspace| {
        assert!(ws.run("ana_rotor_blow"));
        click_seat(ws, 0.5 * MIDDLE[1] + SEAT[1]);
        number(ws, "f_ana_rotor_blow_force", 100.0);
        number(ws, "f_ana_rotor_blow_start", 0.1);
        number(ws, "f_ana_rotor_blow_length", 0.5);
        ws.ok();
        accepted(ws);
    };
    let mut ws = set_up(1000.0, &[]);
    hit(&mut ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert!(matches!(ws.analysis_status(), Some(Status::Failed(_))));
    // Held at a low speed, where the unbalance does nothing.
    let mut held = run_up(1.0);
    held[1].1 = FieldValue::Number(100.0);
    held[2].1 = FieldValue::Number(100.0);
    let mut ws = set_up(1000.0, &held);
    hit(&mut ws);
    let v = values(&mut ws);
    let want = 100.0 / (2.0 * STIFFNESS);
    let got = v.numbers["run_swing"][0];
    assert!((got / want - 1.0).abs() < 0.03, "{got} for {want}");
    assert!((v.numbers["run_time"][0] - 0.35).abs() < 0.02);
}
