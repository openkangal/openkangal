// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rotor Dynamics study of a shaft that twists (docs/design/shaft-line-twisting.md): the short
//! shaft of the rotor tests drives a disc over a soft coupling, so both swing against each
//! other as two discs on a spring.

use crate::analysis::{Restraint, RotorValues};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::rotor_tests::{click_seat, notes_of_results, shaft, solution_of, MIDDLE, SEAT};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use std::f64::consts::PI;

/// kg·m², N·m/rad and N·m·s/rad of the disc behind the coupling.
const DISC: f64 = 1e-4;
const COUPLING: f64 = 50.0;
const DAMPING: f64 = 1e-3;
/// N·m, twice a turn.
const TORQUE: f64 = 2.0;

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

/// kg·m² of the shaft about its axis.
fn own_inertia() -> f64 {
    let of = |[r, length]: [f64; 2]| 0.5 * 7.85e-9 * PI * r.powi(4) * length;
    1e-3 * (of(MIDDLE) + 2.0 * of(SEAT))
}

/// The study with a machine of `discs` in the middle of the shaft.
fn begun(discs: &str) -> Workspace {
    let mut ws = shaft();
    assert!(ws.disabled_reason("ana_coupled_machine").is_some());
    assert!(begin_study(&mut ws, "ana_case_rotor"));
    let way = FieldValue::Choice {
        options: &["ana_rotor_bends", "ana_rotor_twists"],
        selected: 1,
    };
    ws.set_field("f_ana_rotor_way", way);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_shaft_bearing"));
    click_seat(&mut ws, 0.5 * SEAT[1]);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_coupled_machine"));
    click_seat(&mut ws, SEAT[1] + 0.5 * MIDDLE[1]);
    number(&mut ws, "f_ana_line_torque", TORQUE);
    number(&mut ws, "f_ana_line_order", 2.0);
    ws.set_field_text("f_ana_line_discs", discs);
    ws.ok();
    ws
}

fn solved(ws: &mut Workspace) -> RotorValues {
    solution_of(ws).as_rotor().unwrap().clone()
}

#[test]
fn a_disc_behind_a_soft_coupling_swings_against_the_shaft() {
    let mut ws = begun(&format!("{DISC} {COUPLING} {DAMPING} 1"));
    accepted(&ws);
    let v = solved(&mut ws);
    let twist = v.twist.as_ref().unwrap();
    let shaft = own_inertia();
    let both = shaft * DISC / (shaft + DISC);
    let own = (COUPLING / both).sqrt();
    let near = |what: &str, got: f64, want: f64, off: f64| {
        assert!((got / want - 1.0).abs() < off, "{what}: {got} for {want}");
    };
    near(
        "the frequency",
        twist.frequencies[0],
        own / (2.0 * PI),
        0.01,
    );
    assert_eq!(twist.orders, [2.0]);
    // Driven twice a turn it is critical at half as many turns.
    let critical = own * 30.0 / PI / 2.0;
    near("the critical speed", v.first().unwrap(), critical, 0.01);
    let ratio = DAMPING / (2.0 * (COUPLING * both).sqrt());
    near("its damping", v.criticals[0].damping, ratio, 0.02);
    // The torque on the disc goes through the coupling by the share of the
    // shaft in the inertia, as many times as the peak is high.
    let coupling = &twist.torques[1];
    assert!(coupling.name.starts_with("Coupled Machine.1"));
    let most = TORQUE * shaft / (shaft + DISC) / (2.0 * ratio);
    near("the torque", coupling.most, most, 0.03);
    near("where", coupling.at, critical, 0.01);
    assert!(twist.torques[0].shear.unwrap() > 0.0 && coupling.shear.is_none());
    // Results shows them, and the shape.
    assert!(ws.run("ana_results"));
    assert_eq!(ws.list_rows("f_ana_twist_torques").len(), 2);
    assert!(ws.preview.is_some());
    ws.cancel();
    // Without damping that is said.
    assert!(notes_of_results(&mut ws).is_empty());
}

#[test]
fn a_gear_without_its_ratio_is_refused() {
    let ws = begun("1e-4 50 0 0");
    assert!(ws.error.is_some() || ws.active_id().is_some());
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    assert!(study.loads.is_empty());
    assert!(study.takes_restraint(&Restraint::Wheel));
}

/// A stiff coupling lifts the frequency above what turns up to the highest
/// speed: that is told in words of its own.
#[test]
fn nothing_critical_is_told_of_a_line_too() {
    let mut ws = begun(&format!("{DISC} 1e6 0 1"));
    accepted(&ws);
    assert_eq!(solved(&mut ws).first(), None);
    assert_eq!(notes_of_results(&mut ws), ["ana_note_no_twist_critical"]);
}
