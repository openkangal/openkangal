// SPDX-License-Identifier: AGPL-3.0-or-later
//! Missions of a small turbine wheel: a hot, stressed rim, a cooler hub and
//! a cold, unstressed place.

use super::*;
use crate::curve_tests::near;
use crate::{FatigueError, Measure, Note, SnCurve, Strength, StressLife};

fn rupture() -> LarsonMiller {
    let p = |s: f64| [s, 1000.0 * (32.0 - 4.0 * s.log10())];
    LarsonMiller {
        constant: 20.0,
        points: vec![p(20.0), p(1000.0)],
        temperatures: [700.0, 1300.0],
        scatter: 0.0,
        origin: Origin::new(Quality::Typical, "a test"),
    }
}

fn pull(s: f64) -> [f64; 6] {
    [s, 0.0, 0.0, 0.0, 0.0, 0.0]
}

const TAKE_OFF: [f64; 3] = [1000.0, 900.0, 300.0];
const CRUISE: [f64; 3] = [950.0, 850.0, 300.0];

/// Computed at the speed of the take-off; cruise is at 90 percent of it.
fn mission(field: &[[f64; 6]]) -> Mission<'_> {
    let stage = |speed: f64, temperature: &'static [f64], hours: f64| Stage {
        factors: vec![centrifugal(speed, 100_000.0)],
        temperature: Temperature::Field(temperature),
        hours,
    };
    Mission {
        fields: vec![field],
        stages: vec![
            stage(100_000.0, &TAKE_OFF, 0.05),
            stage(90_000.0, &CRUISE, 0.5),
        ],
        stops: true,
        rupture: rupture(),
        rupture_stress: RuptureStress::default(),
        creep: None,
        fatigue: None,
        measure: Measure::SignedVonMises,
        interaction: Interaction::Sum,
        wanted: 1000.0,
    }
}

const FIELD: [[f64; 6]; 3] = [
    [100.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [300.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0; 6],
];

fn run(m: &Mission) -> MissionResult {
    compute_mission(m, &mut |_| true).unwrap()
}

/// At the rim take-off breaks after 10 000 h (100 MPa, 1000 K). Cruise has
/// 81 MPa and 950 K: ten times the hours do a fifth of the damage.
#[test]
fn shares_of_the_rupture_time_add_up() {
    let m = mission(&FIELD);
    let r = run(&m);
    let cruise = 10f64.powf(1000.0 * (32.0 - 4.0 * 81f64.log10()) / 950.0 - 20.0);
    let want = 1000.0 * (0.05 / 1e4 + 0.5 / cruise);
    near(r.creep[0], want, 1e-9);
    near(r.life[0], 1000.0 / want, 1e-9);
    assert_eq!((r.life[2], r.reserve[2]), (f64::INFINITY, f64::INFINITY));
    assert_eq!(r.stage[0], 0);
    assert!(r.strain.is_none());
    assert_eq!(
        r.notes,
        [MissionNote::CreepValues(Quality::Typical, "a test".into())]
    );
}

/// With all stages hotter by the reserve the wanted life is just used up.
#[test]
fn the_reserve_uses_up_the_life() {
    let m = mission(&FIELD);
    let r = run(&m);
    let hotter: Vec<Vec<f64>> = [TAKE_OFF, CRUISE]
        .iter()
        .map(|t| t.iter().map(|t| t + r.reserve[0]).collect())
        .collect();
    let mut hot = m.clone();
    for (stage, t) in hot.stages.iter_mut().zip(&hotter) {
        stage.temperature = Temperature::Field(t);
    }
    near(run(&hot).used[0], 1.0, 1e-6);
}

#[test]
fn starts_and_stops_add_fatigue() {
    let mut m = mission(&FIELD);
    let creep = run(&m).creep[1];
    let curve = SnCurve::slope(100.0, 1e6, 5.0, Some(0.0)).unwrap();
    m.fatigue = Some(Strength::Stress(StressLife::new(curve, Some(800.0), None)));
    let r = run(&m);
    // One cycle from 0 to 300 MPa a mission. A curve of pulsating tests at
    // Goodman's reversed stresses: 150 / (1 - 150/800) between those of its
    // points, straight on logarithms.
    let reversed = |a: f64| a / (1.0 - a / 800.0);
    let top = 100.0 * 1e3f64.powf(0.2);
    let k = 1e3f64.ln() / (reversed(top) / reversed(100.0)).ln();
    let n = 1e6 * (reversed(100.0) / reversed(150.0)).powf(k);
    near(r.fatigue[1], 1000.0 / n, 1e-9);
    near(r.used[1], creep + 1000.0 / n, 1e-9);
    assert_eq!(r.fatigue[2], 0.0);
    assert!(!r.notes.contains(&MissionNote::Fatigue(Note::Estimated)));
    // Without the stops only the change between the stages is left.
    m.stops = false;
    assert!(run(&m).fatigue[1] < 0.01 * r.fatigue[1]);
}

/// The two lines from 1 on the axes meet in the corner.
#[test]
fn the_corner_costs_life_where_both_act() {
    let c = Interaction::Corner {
        fatigue: 0.3,
        creep: 0.3,
    };
    near(c.used(0.3, 0.3), 1.0, 1e-12);
    near(c.used(1.0, 0.0), 1.0, 1e-12);
    near(c.used(0.0, 1.0), 1.0, 1e-12);
    near(c.used(0.15, 0.65), 1.0, 1e-12);
    near(Interaction::Sum.used(0.3, 0.3), 0.6, 1e-12);
    let mut m = mission(&FIELD);
    m.interaction = Interaction::Corner {
        fatigue: 0.6,
        creep: 0.6,
    };
    assert!(matches!(
        compute_mission(&m, &mut |_| true),
        Err(FatigueError::BadInput(_))
    ));
}

#[test]
fn the_strain_of_all_missions() {
    let mut m = mission(&FIELD);
    let law = Norton {
        log_factor: -5.0 * 100f64.ln() + 400_000.0 / (8.314_462_618 * 1000.0) - 1e6f64.ln(),
        stress_exponent: 5.0,
        activation: 400_000.0,
        time_exponent: 1.0,
        origin: Origin::default(),
    };
    near(law.strain(100.0, 1000.0, 1.0), 1e-6, 1e-9);
    let want = law.strain(100.0, 1000.0, 50.0) + law.strain(81.0, 950.0, 500.0);
    m.creep = Some(law);
    let strain = run(&m).strain.unwrap();
    near(strain[0], want, 1e-9);
    assert_eq!(strain[2], 0.0);
}

#[test]
fn the_principal_part_counts_shear_and_pull() {
    let pushed = [pull(-100.0)];
    let mut m = mission(&pushed);
    m.stages = vec![Stage {
        factors: vec![1.0],
        temperature: Temperature::Even(1000.0),
        hours: 1.0,
    }];
    let ductile = run(&m).life[0];
    near(ductile, 1e4, 1e-9);
    // Nothing pulls: a brittle metal does not rupture.
    m.rupture_stress = RuptureStress(1.0);
    assert_eq!(run(&m).life[0], f64::INFINITY);
}

#[test]
fn refused_missions() {
    let m = mission(&FIELD);
    let refused = |change: &dyn Fn(&mut Mission)| {
        let mut m = m.clone();
        change(&mut m);
        compute_mission(&m, &mut |_| true).is_err()
    };
    assert!(refused(&|m| m.stages.clear()));
    assert!(refused(
        &|m| m.stages[0].temperature = Temperature::Even(-3.0)
    ));
    assert!(refused(
        &|m| m.stages[0].temperature = Temperature::Field(&[900.0])
    ));
    assert!(refused(&|m| m.stages[1].factors.push(1.0)));
    assert!(refused(&|m| m.wanted = 0.0));
    assert_eq!(
        compute_mission(&m, &mut |_| false),
        Err(FatigueError::Stopped)
    );
}
