// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steady gases that easily go round in circles, along one line of cells.

use super::*;
use crate::{blocks, Mesh, Place, Start};
use glam::DVec3;

const PLAIN: Gas = Gas {
    gas_constant: 1.0,
    heat_capacity: 3.5,
    warms: None,
    dense: None,
    viscosity: 0.0,
    prandtl: 0.72,
    warming: None,
};

fn settled(mesh: &Mesh, case: &GasCase, rounds: usize, start: Option<Start>) -> GasFlow {
    let options = Options {
        rounds,
        tolerance: 1e-6,
        start,
        ..Options::default()
    };
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let flow = solve_gas(mesh, case, &options, &mut watch).unwrap();
    assert!(flow.converged, "{:?}", flow.rounds.last());
    flow
}

/// Beside a shock the limits of the slopes switch to and fro until the slopes are held
/// (`pace.rs`). When that happens the last digit decides: the same nozzle takes 315 rounds in
/// one build and 1389 in another.
const SHOCKED: usize = 3000;

fn reservoir(pressure: f64) -> GasCondition {
    GasCondition::Total(pressure, None, GasEntering::at(1.0))
}

fn against(pressure: f64) -> GasCondition {
    GasCondition::Pressure(pressure, GasEntering::at(1.0))
}

/// A thin nozzle `1 + 2.2 (x - 1.5)²` over its throat: with a shock in it, with none,
/// in few cells and in more.
#[test]
fn a_nozzle_settles() {
    let wide = 0.01;
    for (cells, behind) in [(50, 0.43076), (100, 0.43076), (50, 1e-3)] {
        let mesh = blocks([cells, 1, 1], [false; 3], |p| {
            let x = 3.0 * p.x;
            let area = 1.0 + 2.2 * (x - 1.5).powi(2);
            DVec3::new(x, wide * area * (p.y - 0.5), wide * p.z)
        });
        let case = GasCase::new(PLAIN)
            .with(Place::Side(0), reservoir(1.0))
            .with(Place::Side(1), against(behind));
        let flow = settled(&mesh, &case, SHOCKED, None);
        let most = wide * wide * hand::choked_flow(1.4, 1.0, 1.0, 1.0);
        let off = flow.openings[1].mass_flow / most + 1.0;
        assert!(off.abs() < 3e-3, "{cells} {behind}: {off}");
        let at = flow.choked.unwrap().x;
        assert!((at - 1.5).abs() < 0.1, "{cells} {behind}: choked at {at}");
    }
    // Nearly the same pressure behind it: nowhere as fast as sound.
    let mesh = blocks([50, 1, 1], [false; 3], |p| {
        let x = 3.0 * p.x;
        let area = 1.0 + 2.2 * (x - 1.5).powi(2);
        DVec3::new(x, wide * area * (p.y - 0.5), wide * p.z)
    });
    let case = GasCase::new(PLAIN)
        .with(Place::Side(0), reservoir(1.0))
        .with(Place::Side(1), against(0.998));
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let flow = solve_gas(&mesh, &case, &Options::default(), &mut watch).unwrap();
    assert_eq!(flow.choked, None);
}

/// Gas in a closed room that presses harder than the reservoir goes back into it until
/// both are alike.
#[test]
fn a_reservoir_takes_gas_back() {
    let mesh = blocks([12, 1, 1], [false; 3], |p| p);
    let case = GasCase::new(PLAIN).with(Place::Side(0), reservoir(1.2));
    let start = Start {
        pressure: vec![1.5; 12],
        temperature: vec![1.0; 12],
        ..Start::default()
    };
    let flow = settled(&mesh, &case, 1000, Some(start));
    for p in &flow.pressure {
        assert!((p - 1.2).abs() < 1e-3, "{p}");
    }
}

/// Burnt gas of 1400 K through the same nozzle: what its throat lets through follows
/// from its own heat capacity, looked for here in small steps from the reservoir on.
#[test]
fn burnt_gas_chokes_by_its_own_heat_capacity() {
    let feed = kangal_burn::Feed::new(kangal_burn::Fuel::Kerosene, 3.0);
    let burnt = kangal_burn::flame_complete(&feed, 4e5).unwrap().mixture;
    let gas = Gas::of_mixture(&burnt).unwrap().without_friction();
    let (pressure, warm) = (4e5, 1400.0);
    let through = |t: f64| {
        let speed = (2.0 * (gas.enthalpy(warm) - gas.enthalpy(t))).sqrt();
        speed * pressure * gas.pressed_by(warm, t) / (gas.gas_constant * t)
    };
    let most = (0..4000)
        .map(|i| through(warm * (1.0 - 1e-4 * f64::from(i))))
        .fold(0.0, f64::max);
    // With the heat capacity of the cold gas it would be more by a part that counts.
    let cold = hand::choked_flow(gas.heat_ratio_at(298.15), gas.gas_constant, pressure, warm);
    assert!(cold / most > 1.01);
    let wide = 0.01;
    let mesh = blocks([50, 1, 1], [false; 3], |p| {
        let x = 3.0 * p.x;
        let area = 1.0 + 2.2 * (x - 1.5).powi(2);
        DVec3::new(x, wide * area * (p.y - 0.5), wide * p.z)
    });
    let enters = GasEntering::at(warm);
    let case = GasCase::new(gas)
        .with(Place::Side(0), GasCondition::Total(pressure, None, enters))
        .with(Place::Side(1), GasCondition::Pressure(1e4, enters));
    let flow = settled(&mesh, &case, SHOCKED, None);
    let leaves = flow.openings[1];
    let off = leaves.mass_flow / (wide * wide * most) + 1.0;
    assert!(off.abs() < 3e-3, "{off}");
    assert!((leaves.total_temperature / warm - 1.0).abs() < 1e-3);
}

/// What comes in is told by the place: swirl that grows with the radius goes through a
/// straight ring as it came.
#[test]
fn gas_comes_as_each_place_tells() {
    let mesh = blocks([3, 6, 1], [false; 3], |p| p);
    let turned = |p: DVec3| DVec3::new(1.0, 0.0, 0.5 * p.y).normalize();
    let by = ComesBy(std::sync::Arc::new(move |p| Comes {
        pressure: 1.1,
        temperature: 1.0 + 0.1 * p.y,
        along: turned(p),
    }));
    let case = GasCase::new(PLAIN)
        .with(
            Place::Side(0),
            GasCondition::TotalBy(by, GasEntering::at(1.0)),
        )
        .with(
            Place::Side(1),
            GasCondition::PressureBy(
                crate::ByPlace(std::sync::Arc::new(|_| 1.0)),
                GasEntering::at(1.0),
            ),
        );
    let edges = super::edges::Edges::new(&mesh, &crate::scheme::Cells::fluid(&mesh), &case);
    let edges = edges.unwrap();
    let rests = super::point::Point {
        velocity: DVec3::ZERO,
        pressure: 1.0,
        temperature: 1.0,
    };
    let mut seen = 0;
    for (i, b) in mesh.bounds.iter().enumerate() {
        if b.place == Place::Side(0) {
            let at = mesh.bound_centre(b);
            let q = edges.at(i, &PLAIN, DVec3::NEG_X, &rests);
            assert!(q.velocity.normalize().distance(turned(at)) < 1e-12);
            let total = q.temperature + 0.5 * q.velocity.length_squared() / 3.5;
            assert!((total - 1.0 - 0.1 * at.y).abs() < 1e-12);
            seen += 1;
        }
    }
    assert_eq!(seen, 6);
}
