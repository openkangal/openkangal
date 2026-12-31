// SPDX-License-Identifier: AGPL-3.0-or-later
//! A hole in a wall against the numbers of it by hand, and a channel that gains all of what its
//! holes bring.

use super::*;
use crate::{blocks, solve_gas, GasCondition, GasEntering, Mesh, Motion, Options, Wall, Watch};

/// A gas whose density is 8 kg/m³ at 1 bar and 800 K.
fn gas() -> Gas {
    let gas_constant = 1e5 / (8.0 * 800.0);
    Gas {
        gas_constant,
        heat_capacity: 3.5 * gas_constant,
        ..Gas::AIR
    }
}

/// kg/s: 8 kg/m³ at 90 m/s through 0.5 mm.
const MASS: f64 = 8.0 * 90.0 * 0.25 * PI * 25e-8;

/// 0.5 mm at 30 degrees, 90 m/s: 1.413717e-4 kg/s, a mouth of 0.392699 mm², 45 m/s square to
/// the wall, a push along it of 0.0110188 N.
fn jet(gas: &Gas) -> Jet {
    let diameter = 5e-4;
    // Brought to rest it is a little warmer than the 800 K in the hole.
    let temperature = gas.at_enthalpy(gas.enthalpy(800.0) + 0.5 * 90.0 * 90.0);
    Jet {
        place: Place::Side(2),
        at: DVec3::new(0.01, 0.0, 0.005),
        up: DVec3::Y,
        along: DVec3::X,
        diameter,
        angle: 30f64.to_radians(),
        fed: Fed::Mass(MASS),
        temperature,
        turns: None,
    }
}

#[test]
fn a_hole_brings_what_was_worked_out_by_hand() {
    let gas = gas();
    let own = jet(&gas);
    assert!((MASS / 1.413_717e-4 - 1.0).abs() < 1e-6);
    assert!((own.mouth() / 0.392_699e-6 - 1.0).abs() < 1e-5);
    let (speed, temperature, choked) = own.leaves(&gas, MASS, 1e5);
    assert!((speed - 90.0).abs() < 1e-6 && (temperature - 800.0).abs() < 1e-6 && !choked);
    let way = own.way() * speed;
    assert!((way.y - 45.0).abs() < 1e-6);
    assert!((MASS * way.x - 0.011_018_8).abs() < 1e-6);
    // Against 4 kg/m³ at 300 m/s.
    let seen = JetSeen {
        place: own.place,
        at: own.at,
        mass: MASS,
        speed,
        density: 8.0,
        beside: [300.0, 4.0],
        choked,
        cells: 1.0,
    };
    assert!((seen.blowing() - 0.6).abs() < 1e-9 && (seen.push() - 0.18).abs() < 1e-9);
    // The points of the mouth lie in its ellipse, their middle in its own.
    let points: Vec<DVec3> = own.spread().collect();
    let middle = points.iter().sum::<DVec3>() / points.len() as f64;
    assert!(middle.distance(own.at) < 1e-12);
    assert!(points.iter().all(|p| {
        let v = *p - own.at;
        (v.x / 5e-4).powi(2) + (v.z / 2.5e-4).powi(2) < 1.0
    }));
}

#[test]
fn a_hole_that_would_outrun_sound_is_told() {
    let gas = gas();
    let own = jet(&gas);
    let (speed, temperature, choked) = own.leaves(&gas, 20.0 * MASS, 1e5);
    assert!(choked && (speed / gas.sound(temperature) - 1.0).abs() < 1e-9);
}

/// From a pressure behind it a hole gives what a nozzle does: nothing against as much, by the
/// speed of a small difference, and no more than the speed of sound lets through.
#[test]
fn a_hole_fed_by_a_pressure_blows_by_what_it_meets() {
    let gas = Gas::AIR.without_friction();
    let from = |pressure: f64| Jet {
        fed: Fed::From {
            pressure,
            part: 0.8,
        },
        temperature: 300.0,
        ..jet(&gas)
    };
    let hole = 0.25 * PI * 25e-8;
    assert_eq!(from(1e5).passes(&gas, 1e5), 0.0);
    let slow = 0.8 * hole * (2.0 * 1e5 / (gas.gas_constant * 300.0) * 100.0).sqrt();
    assert!((from(1.001e5).passes(&gas, 1e5) / slow - 1.0).abs() < 2e-3);
    let ratio = gas.heat_ratio_at(300.0);
    let most = 0.8 * hole * crate::gas::hand::choked_flow(ratio, gas.gas_constant, 4e5, 300.0);
    // The heat ratio of the gas changes a little on the way.
    assert!((from(4e5).passes(&gas, 1e5) / most - 1.0).abs() < 3e-3);
    let less = from(4e5).passes(&gas, 1.5e5) / from(4e5).passes(&gas, 1e5);
    assert!((less - 1.0).abs() < 1e-9, "{less}");
}

/// A channel of 40 x 10 x 10 mm with two holes in its floor.
fn channel() -> Mesh {
    blocks([16, 6, 6], [false; 3], |p| {
        DVec3::new(0.04 * p.x, 0.01 * p.y, 0.01 * p.z)
    })
}

/// What leaves is what comes and what the holes bring: mass, energy, and without friction the
/// push along the channel.
#[test]
fn a_channel_gains_what_its_holes_bring() {
    let mesh = channel();
    let gas = Gas::AIR.without_friction();
    let warm = GasEntering::at(400.0);
    let (enters, blown) = (0.012, 3e-4);
    let mut case = GasCase::new(gas)
        .with(Place::Side(0), GasCondition::MassFlow(enters, None, warm))
        .with(Place::Side(1), GasCondition::Pressure(1e5, warm));
    let slips = Wall {
        motion: Motion::Slip,
        ..Wall::default()
    };
    for side in 2..6 {
        let wall = GasCondition::Wall(slips.clone());
        case.conditions.push((Place::Side(side), wall));
    }
    case.jets = [0.01, 0.018]
        .map(|x| Jet {
            place: Place::Side(2),
            at: DVec3::new(x, 0.0, 0.005),
            up: DVec3::Y,
            along: DVec3::X,
            diameter: 2e-3,
            angle: 30f64.to_radians(),
            fed: Fed::Mass(blown),
            temperature: 300.0,
            turns: None,
        })
        .to_vec();
    let options = Options {
        rounds: 4000,
        tolerance: 1e-7,
        ..Options::default()
    };
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let flow = solve_gas(&mesh, &case, &options, &mut watch).unwrap();
    assert!(flow.converged, "{:?}", flow.rounds.last());
    let of = |p: Place| *flow.opening(p).unwrap();
    let (front, holes, back) = (of(Place::Side(0)), of(Place::Side(2)), of(Place::Side(1)));
    assert!((holes.mass_flow - 2.0 * blown).abs() < 1e-15);
    assert!((back.mass_flow + enters + 2.0 * blown).abs() < 1e-5 * enters);
    let mixed = (enters * front.total_temperature + 2.0 * blown * 300.0) / (enters + 2.0 * blown);
    assert!(
        (back.total_temperature - mixed).abs() < 0.05,
        "{} {mixed}",
        back.total_temperature
    );
    assert!(flow.mass_error.abs() < 1e-5);

    // Pressure and motion at both ends, cell by cell, and what the holes push.
    let through = |place: Place| -> f64 {
        (mesh.bounds.iter().filter(|b| b.place == place))
            .map(|b| {
                let c = b.cell as usize;
                let u = flow.velocity[c].x;
                (flow.pressure[c] + flow.density[c] * u * u) * b.area.length()
            })
            .sum()
    };
    let pushed: f64 = flow
        .jets
        .iter()
        .map(|j| j.mass * j.speed * 30f64.to_radians().cos())
        .sum();
    let gained = through(Place::Side(1)) - through(Place::Side(0));
    assert!((gained / pushed - 1.0).abs() < 0.05, "{gained} {pushed}");
}
