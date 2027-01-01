// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part of a ring gives what the whole ring gives, number for number: vectors that
//! cross from side to side are turned.

use crate::{
    blocks, solve, Axis, Case, Condition, Entering, Flow, Fluid, Heat, Mesh, Motion, Options,
    Place, Rule, Shape, Turbulence, Velocity, Wall, WallHeat, Watch, Zone,
};
use glam::DVec3;
use std::sync::Arc;

const PARTS: usize = 5;
const AROUND: usize = 8;
const OUTWARD: usize = 10;
const INNER: Place = Place::Side(0);
const OUTER: Place = Place::Side(1);
const OIL: Fluid = Fluid {
    density: 2.0,
    viscosity: 0.02,
    conductivity: 0.05,
    heat_capacity: 3.0,
    expansion: 0.0,
};
const AXIS: Axis = Axis {
    through: DVec3::ZERO,
    rate: DVec3::Z,
};

/// So many parts of a ring from 1 m to 2 m.
fn ring(parts: usize) -> Mesh {
    let pitch = std::f64::consts::TAU / PARTS as f64;
    let whole = parts == PARTS;
    let mut mesh = blocks([OUTWARD, AROUND * parts, 2], [false, whole, false], |p| {
        let (r, a) = (1.0 + p.x, pitch * parts as f64 * p.y);
        DVec3::new(r * a.cos(), r * a.sin(), 0.3 * p.z)
    });
    if !whole {
        let sides = (Place::Side(2), Place::Side(3));
        mesh.join_sector(sides, DVec3::ZERO, DVec3::Z, pitch)
            .unwrap();
    }
    mesh
}

fn run(mesh: &Mesh, case: &Case) -> Flow {
    let options = Options {
        tolerance: 1e-9,
        rounds: 1500,
        ..Options::default()
    };
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let flow = solve(mesh, case, &options, &mut watch).unwrap();
    assert!(flow.converged, "{:?}", flow.rounds.last());
    flow
}

/// Fluid comes in swirling at the inner side and warms at the outer one.
fn swirl(turbulence: Turbulence) -> Case {
    let comes = Velocity::Field(Arc::new(|p: DVec3| {
        let out = p.with_z(0.0).normalize();
        out * 0.4 + DVec3::Z.cross(out) * 0.7
    }));
    let warm = Wall {
        motion: Motion::Turning(AXIS),
        heat: WallHeat::Temperature(1.0),
        ..Wall::default()
    };
    let mut case = Case::new(OIL)
        .with(INNER, Condition::Velocity(comes, Entering::default()))
        .with(Place::Side(4), Condition::Wall(warm))
        .with(OUTER, Condition::Pressure(0.0, Entering::default()));
    case.heat = Heat::Carried;
    case.turbulence = turbulence;
    case
}

fn alike(case: &Case) {
    let (whole, part) = (ring(PARTS), ring(1));
    let (a, b) = (run(&whole, case), run(&part, case));
    // Of the whole, the cells of the first part, by their places.
    for (i, c) in part.centre.iter().enumerate() {
        let same = whole.centre.iter().position(|o| (*o - *c).length() < 1e-9);
        let same = same.unwrap();
        assert!((a.velocity[same] - b.velocity[i]).length() < 1e-6, "{c}");
        assert!((a.pressure[same] - b.pressure[i]).abs() < 1e-6, "{c}");
        if !b.temperature.is_empty() {
            let off = a.temperature[same] - b.temperature[i];
            assert!(off.abs() < 1e-6, "{c}: {off}");
        }
    }
    let moment = |f: &Flow| f.force(|p| p == Place::Side(4), DVec3::ZERO).moment.z;
    assert!((moment(&a) / moment(&b) / PARTS as f64 - 1.0).abs() < 1e-6);
}

#[test]
fn a_part_of_a_ring_flows_as_the_whole() {
    alike(&swirl(Turbulence::Laminar));
}

#[test]
fn a_part_of_a_ring_flows_as_the_whole_when_turbulent() {
    let mut case = swirl(Turbulence::Sst);
    case.fluid.viscosity = 2e-4;
    alike(&case);
}

/// A still drum round a turning one brakes as a round drum does, also where it is cut into pieces
/// that lean out of the round: they are no paddles.
#[test]
fn a_still_wall_in_pieces_does_not_brake_like_paddles() {
    let torque = |waves: f64| {
        let pitch = std::f64::consts::TAU / PARTS as f64;
        let mut mesh = blocks([OUTWARD, 4 * AROUND, 2], [false; 3], |p| {
            let leans = 1.0 + waves * p.x * (16.0 * std::f64::consts::PI * p.y).sin();
            let (r, a) = ((1.0 + p.x) * leans, pitch * p.y);
            DVec3::new(r * a.cos(), r * a.sin(), 0.3 * p.z)
        });
        let sides = (Place::Side(2), Place::Side(3));
        mesh.join_sector(sides, DVec3::ZERO, DVec3::Z, pitch)
            .unwrap();
        let turning = Condition::Wall(Wall {
            motion: Motion::Turning(AXIS),
            ..Wall::default()
        });
        let mut case = Case::new(OIL).with(OUTER, Condition::Wall(Wall::default()));
        for side in [INNER, Place::Side(4), Place::Side(5)] {
            case = case.with(side, turning.clone());
        }
        case.zones = vec![Zone {
            shape: Shape::Everywhere,
            rule: Rule::Turning(AXIS),
        }];
        let flow = run(&mesh, &case);
        flow.force(|p| p != OUTER, DVec3::ZERO).moment.z
    };
    let round = torque(0.0);
    // 15 % and 53 % more when such pieces took fluid in at rest.
    for (waves, off) in [(0.005, 0.03), (0.02, 0.08)] {
        let pieces = torque(waves);
        assert!((pieces / round - 1.0).abs() < off, "{pieces} {round}");
    }
}

/// In a drum that turns with all its walls the fluid turns along: at rest to one
/// who turns too, with the pressure of its weight outwards.
#[test]
fn fluid_turns_with_its_drum() {
    let turning = || {
        Condition::Wall(Wall {
            motion: Motion::Turning(AXIS),
            ..Wall::default()
        })
    };
    let mut case = (0..6)
        .filter(|s| ![2, 3].contains(s))
        .fold(Case::new(OIL), |c, s| c.with(Place::Side(s), turning()));
    case.zones = vec![Zone {
        shape: Shape::Everywhere,
        rule: Rule::Turning(AXIS),
    }];
    let mesh = ring(1);
    let flow = run(&mesh, &case);
    let base = |i: usize| flow.pressure[i] - mesh.centre[i].truncate().length_squared();
    for i in 0..mesh.cells() {
        let should = AXIS.velocity(mesh.centre[i]);
        assert!((flow.velocity[i] - should).length() < 0.01, "{i}");
        // Half the density times the square of the speed, up to a constant.
        assert!((base(i) - base(0)).abs() < 0.02, "{i}");
    }
}
