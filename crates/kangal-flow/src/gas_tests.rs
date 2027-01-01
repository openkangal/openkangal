// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flow of a gas in simple rooms.

use super::*;
use crate::{blocks, limit_threads, Axis, Mesh, Motion, Place, Start, Time, Wall};
use glam::{DVec2, DVec3};

/// Heat capacity and gas constant for a ratio of 1.4, the constant one.
const PLAIN: Gas = Gas {
    gas_constant: 1.0,
    heat_capacity: 3.5,
    warms: None,
    dense: None,
    viscosity: 0.0,
    prandtl: 0.72,
    warming: None,
};

fn run(mesh: &Mesh, case: &GasCase, options: &Options) -> GasFlow {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    solve_gas(mesh, case, options, &mut watch).unwrap()
}

/// A block whose cells are bent, its sides flat.
fn bent(count: [usize; 3]) -> Mesh {
    blocks(count, [false; 3], |p| {
        let swing = |v: f64| (std::f64::consts::PI * v).sin();
        p + DVec3::new(0.05, 0.04, -0.03) * swing(p.x) * swing(p.y) * swing(p.z)
    })
}

#[test]
fn a_stream_passes_bent_cells_unchanged() {
    let mesh = bent([6, 5, 4]);
    let speed = DVec3::new(0.8, 0.3, -0.2);
    let stream = GasCondition::Stream(speed, 1.0, GasEntering::at(1.0));
    let case = (0..6).fold(GasCase::new(PLAIN), |c, s| {
        c.with(Place::Side(s), stream.clone())
    });
    let options = Options {
        rounds: 5,
        ..Options::default()
    };
    let flow = run(&mesh, &case, &options);
    for (u, p) in flow.velocity.iter().zip(&flow.pressure) {
        assert!((*u - speed).length() < 1e-12 && (p - 1.0).abs() < 1e-12);
    }
    assert!(flow.mass_error.abs() < 1e-12);
}

#[test]
fn a_shock_runs_through_a_tube() {
    let n = 200;
    let mesh = blocks([n, 1, 1], [false; 3], |p| p * DVec3::new(1.0, 0.1, 0.1));
    let left = |i: usize| i < n / 2;
    let options = Options {
        rounds: 30,
        tolerance: 1e-6,
        time: Some(Time {
            step: 0.002,
            steps: 100,
        }),
        start: Some(Start {
            velocity: vec![DVec3::ZERO; n],
            pressure: (0..n).map(|i| if left(i) { 1.0 } else { 0.1 }).collect(),
            temperature: (0..n).map(|i| if left(i) { 1.0 } else { 0.8 }).collect(),
            ..Start::default()
        }),
        ..Options::default()
    };
    let flow = run(&mesh, &GasCase::new(PLAIN), &options);
    assert!(flow.converged);
    let at = |x: f64| (x * n as f64) as usize;
    // Sod 1978, exact: between the waves and beyond the shock at 0.850.
    for (x, density, speed, pressure) in [
        (0.10, 1.0, 0.0, 1.0),
        (0.58, 0.42632, 0.92745, 0.30313),
        (0.77, 0.26557, 0.92745, 0.30313),
        (0.95, 0.125, 0.0, 0.1),
    ] {
        let i = at(x);
        assert!(
            (flow.density[i] - density).abs() < 0.01 * density,
            "{x} {}",
            flow.density[i]
        );
        assert!(
            (flow.velocity[i].x - speed).abs() < 0.01,
            "{x} {}",
            flow.velocity[i].x
        );
        assert!(
            (flow.pressure[i] - pressure).abs() < 0.01 * pressure,
            "{x} {}",
            flow.pressure[i]
        );
    }
    let half = (0..n).rev().find(|&i| flow.pressure[i] > 0.2).unwrap();
    let front = (half as f64 + 1.0) / n as f64;
    assert!((front - 0.8504).abs() < 0.008, "{front}");
}

/// A twelfth of a drum around z, closed, that turns with its walls.
fn drum() -> (Mesh, Axis) {
    let pitch = std::f64::consts::TAU / 12.0;
    let mut mesh = blocks([10, 6, 4], [false; 3], |p| {
        let out = DVec2::from_angle(pitch * p.y) * (0.5 + 0.5 * p.x);
        DVec3::new(out.x, out.y, 0.2 * p.z)
    });
    let sides = (Place::Side(2), Place::Side(3));
    mesh.join_sector(sides, DVec3::ZERO, DVec3::Z, pitch)
        .unwrap();
    let axis = Axis {
        through: DVec3::ZERO,
        rate: DVec3::Z * 0.8,
    };
    (mesh, axis)
}

#[test]
fn gas_in_a_turning_drum_turns_with_it() {
    let (mesh, axis) = drum();
    let wall = GasCondition::Wall(Wall {
        motion: Motion::Turning(axis),
        heat: crate::WallHeat::Temperature(1.0),
        ..Wall::default()
    });
    let mut case = [0, 1, 4, 5].into_iter().fold(GasCase::new(PLAIN), |c, s| {
        c.with(Place::Side(s), wall.clone())
    });
    case.gas.viscosity = 0.05;
    case.turning = Some(axis);
    let options = Options {
        rounds: 3000,
        tolerance: 1e-8,
        start: Some(Start {
            pressure: vec![1.0; mesh.fluid],
            temperature: vec![1.0; mesh.fluid],
            ..Start::default()
        }),
        ..Options::default()
    };
    let flow = run(&mesh, &case, &options);
    assert!(flow.converged, "{:?}", flow.rounds.last());
    let at = |i: usize| mesh.centre[i].truncate().length();
    let (inner, outer) = (0, 9);
    for i in 0..mesh.fluid {
        let off = flow.velocity[i] - axis.velocity(mesh.centre[i]);
        // One part in a hundred of the speed outside, with ten cells across.
        assert!(off.length() < 0.008, "{off}");
    }
    // The pressure bears the turning gas: p ~ exp(rate² r² / 2RT).
    let rise = (flow.pressure[outer] / flow.pressure[inner]).ln();
    let exact = 0.5 * 0.64 * (at(outer).powi(2) - at(inner).powi(2));
    assert!((rise / exact - 1.0).abs() < 0.01, "{rise} {exact}");
}

/// Gas without friction that turns in a drum which stands still goes on turning, also where the
/// drum is cut into pieces that lean a little out of the round: they are no paddles.
#[test]
fn a_still_wall_in_pieces_does_not_beat_the_gas() {
    let pitch = std::f64::consts::TAU / 12.0;
    let mut mesh = blocks([10, 6, 4], [false; 3], |p| {
        let waves = 1.0 + 0.02 * p.x * (2.0 * std::f64::consts::TAU * p.y).sin();
        let out = DVec2::from_angle(pitch * p.y) * (0.5 + 0.5 * p.x) * waves;
        DVec3::new(out.x, out.y, 0.2 * p.z)
    });
    let sides = (Place::Side(2), Place::Side(3));
    mesh.join_sector(sides, DVec3::ZERO, DVec3::Z, pitch)
        .unwrap();
    let axis = Axis {
        through: DVec3::ZERO,
        rate: DVec3::Z * 0.8,
    };
    let still = GasCondition::Wall(Wall::default());
    let mut case = [0, 1, 4, 5].into_iter().fold(GasCase::new(PLAIN), |c, s| {
        c.with(Place::Side(s), still.clone())
    });
    case.turning = Some(axis);
    let bears = |c: &DVec3| (0.5 * 0.64 * c.truncate().length_squared()).exp();
    let options = Options {
        rounds: 400,
        tolerance: 1e-9,
        start: Some(Start {
            velocity: mesh.centre.iter().map(|c| axis.velocity(*c)).collect(),
            pressure: mesh.centre.iter().map(bears).collect(),
            temperature: vec![1.0; mesh.fluid],
            ..Start::default()
        }),
        ..Options::default()
    };
    let flow = run(&mesh, &case, &options);
    for i in 0..mesh.fluid {
        let off = flow.velocity[i] - axis.velocity(mesh.centre[i]);
        assert!(off.length() < 0.01, "{off}");
        assert!(
            (flow.temperature[i] - 1.0).abs() < 0.01,
            "{}",
            flow.temperature[i]
        );
    }
}

#[test]
fn sides_that_do_not_match_are_refused() {
    let mut mesh = blocks([2; 3], [false; 3], |p| p);
    let sides = (Place::Side(2), Place::Side(3));
    let asked = mesh.join_sector(sides, DVec3::ZERO, DVec3::Z, 0.3);
    assert!(matches!(asked, Err(FlowError::BadInput(_))));
    assert_eq!(mesh.bounds.len(), 24);
}

/// A channel from a reservoir against a pressure.
fn channel(gas: Gas) -> GasCase {
    GasCase::new(gas)
        .with(
            Place::Side(0),
            GasCondition::Total(1.2, None, GasEntering::at(1.0)),
        )
        .with(
            Place::Side(1),
            GasCondition::Pressure(1.0, GasEntering::at(1.0)),
        )
}

#[test]
fn a_reservoir_gives_the_speed_of_its_pressure() {
    let mesh = bent([12, 3, 3]);
    let options = Options {
        rounds: 2000,
        tolerance: 1e-9,
        ..Options::default()
    };
    let case = channel(PLAIN);
    let flow = run(&mesh, &case, &options);
    assert!(flow.converged, "{:?}", flow.rounds.last());
    let warmth = 1.2f64.powf(1.0 / 3.5);
    let speed = (2.0 * 3.5 * (1.0 - 1.0 / warmth)).sqrt();
    for u in &flow.velocity {
        assert!((u.x - speed).abs() < 2e-3 * speed, "{} {speed}", u.x);
    }
    let (enters, leaves) = (flow.openings[0], flow.openings[1]);
    assert!((enters.total_pressure - 1.2).abs() < 1e-9);
    assert!((leaves.total_pressure - 1.2).abs() < 1e-3);
    assert!((leaves.total_temperature - 1.0).abs() < 1e-4);
    assert!(flow.mass_error.abs() < 1e-7 && flow.energy_error.abs() < 1e-6);
    let quality = flow.quality(&mesh.volume, case.turbulence);
    assert_eq!(quality.verdict, crate::Verdict::Good, "{quality:?}");
}

#[test]
fn the_number_of_threads_changes_nothing() {
    let mesh = bent([30, 20, 20]);
    let mut case = channel(PLAIN);
    case.gas.viscosity = 1e-3;
    case.turbulence = Turbulence::Sst;
    let options = Options {
        rounds: 4,
        ..Options::default()
    };
    limit_threads(1);
    let one = run(&mesh, &case, &options);
    limit_threads(3);
    let three = run(&mesh, &case, &options);
    limit_threads(usize::MAX);
    assert_eq!(one, three);
}

#[test]
fn values_without_sense_are_refused() {
    let mesh = blocks([2; 3], [false; 3], |p| p);
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let case = GasCase::new(PLAIN).with(
        Place::Side(0),
        GasCondition::Pressure(-1.0, GasEntering::at(1.0)),
    );
    let asked = solve_gas(&mesh, &case, &Options::default(), &mut watch);
    assert_eq!(asked, Err(FlowError::BadInput("absolute pressure")));
}

/// A sixth of a ring with a ball that both its ends cut.
fn ring_with_ball() -> Mesh {
    let pitch = std::f64::consts::TAU / 6.0;
    let ball = crate::Ball {
        centre: DVec3::new(1.5, 0.05, 0.5),
        radius: 0.2,
        face: 7,
    };
    let walls = crate::Repeated::new(ball, DVec3::ZERO, DVec3::Z, 6);
    let room = crate::Room::Around(crate::Around {
        through: DVec3::ZERO,
        axis: DVec3::Z,
        from: DVec3::X,
        angle: pitch,
        radius: [1.0, 2.0],
        along: [0.0, 1.0],
        openings: Vec::new(),
        inside: false,
    });
    let mut fine = crate::Fineness::even(0.13);
    fine.at_walls = 2;
    crate::build(&walls, &room, &fine, &|| false).unwrap().mesh
}

#[test]
fn a_ring_is_closed_across_its_ends() {
    let mesh = ring_with_ball();
    let sector = mesh.sector.unwrap();
    assert!(sector.first < mesh.faces.len());
    assert!(mesh.worst_gap() < 1e-10, "{}", mesh.worst_gap());
    let ring = std::f64::consts::PI / 6.0 * 3.0;
    let ball = 4.0 / 3.0 * std::f64::consts::PI * 0.2f64.powi(3);
    let volume: f64 = mesh.volume.iter().sum();
    assert!((volume / (ring - ball) - 1.0).abs() < 0.01, "{volume}");
    // As much of the ball on either side of the end.
    let skin: f64 = (mesh.bounds.iter())
        .filter(|b| b.place == Place::Wall(7))
        .map(|b| b.area.length())
        .sum();
    assert!(
        (skin / (4.0 * std::f64::consts::PI * 0.04) - 1.0).abs() < 0.02,
        "{skin}"
    );
}

#[test]
fn a_stream_along_the_axis_passes_a_ring_unchanged() {
    let mut mesh = ring_with_ball();
    // The ball lets it through.
    mesh.bounds
        .iter_mut()
        .for_each(|b| b.place = Place::Side(0));
    let stream = GasCondition::Stream(DVec3::Z * 0.6, 1.0, GasEntering::at(1.0));
    let mut case = GasCase::new(PLAIN).with(Place::Side(0), stream);
    case.gas.viscosity = 1e-3;
    let options = Options {
        rounds: 5,
        ..Options::default()
    };
    let flow = run(&mesh, &case, &options);
    for u in &flow.velocity {
        assert!((*u - DVec3::Z * 0.6).length() < 1e-9, "{u}");
    }
}

#[test]
fn two_viscosities_give_the_law_back() {
    let air = Gas::AIR;
    let known = [250.0, 900.0].map(|t| (t, air.viscosity_at(t)));
    let found = air.with_viscosities(known).unwrap();
    assert!((found.viscosity_at(500.0) / air.viscosity_at(500.0) - 1.0).abs() < 1e-12);
    // A liquid gets thinner when it is warm.
    assert_eq!(air.with_viscosities([(300.0, 1e-3), (350.0, 4e-4)]), None);
}

/// Into the void the end of a channel lets through what its throat can.
#[test]
fn an_open_end_chokes() {
    let mesh = blocks([12, 1, 1], [false; 3], |p| p);
    let mut case = channel(PLAIN);
    case.conditions[1].1 = GasCondition::Pressure(0.01, GasEntering::at(1.0));
    let options = Options {
        rounds: 1000,
        tolerance: 1e-6,
        ..Options::default()
    };
    let flow = run(&mesh, &case, &options);
    assert!(flow.converged, "{:?}", flow.rounds.last());
    let most = hand::choked_flow(1.4, 1.0, 1.2, 1.0);
    let leaves = flow.openings[1];
    assert!(
        (leaves.mass_flow / most + 1.0).abs() < 1e-3,
        "{leaves:?} {most}"
    );
    assert!((leaves.mach - 1.0).abs() < 0.02, "{leaves:?}");
}
