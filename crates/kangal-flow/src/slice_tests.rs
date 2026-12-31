// SPDX-License-Identifier: AGPL-3.0-or-later
//! Round and flat flows in one layer of cells, against what is known of them
//! (docs/design/flow-sections.md).

use crate::{
    build, solve, Around, Axis, Case, Condition, Fineness, Flow, Fluid, Mesh, Motion, NoWalls,
    Options, Place, Room, Slab, Wall, Watch,
};
use glam::DVec3;
use std::f64::consts::{PI, TAU};

const PLAIN: Fluid = Fluid {
    density: 1.0,
    viscosity: 1.0,
    conductivity: 1.0,
    heat_capacity: 1.0,
    expansion: 0.0,
};
const ANGLE: f64 = 5.0 * PI / 180.0;

fn ran(mesh: &Mesh, case: &Case) -> Flow {
    let options = Options {
        rounds: 3000,
        tolerance: 1e-8,
        ..Options::default()
    };
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    solve(mesh, case, &options, &mut watch).unwrap()
}

fn moves(motion: Motion) -> Condition {
    Condition::Wall(Wall {
        motion,
        ..Wall::default()
    })
}

/// Between two tubes the inner turns: the torque for each metre is 16 pi / 3, and the pressure
/// rises outwards by 0.2172.
#[test]
fn a_slice_between_two_tubes_knows_their_torque() {
    let room = Room::Around(Around {
        through: DVec3::ZERO,
        axis: DVec3::Z,
        from: DVec3::X,
        angle: ANGLE,
        radius: [1.0, 2.0],
        along: [0.0, 0.1],
        openings: Vec::new(),
        inside: false,
    });
    let fine = Fineness {
        size: DVec3::new(1.0 / 16.0, 1.0, 0.1),
        keep: [false, true, false],
        ..Fineness::even(1.0)
    };
    let mesh = build(&NoWalls, &room, &fine, &|| false).unwrap().mesh;
    assert_eq!(mesh.fluid, 32);
    let turning = Motion::Turning(Axis {
        through: DVec3::ZERO,
        rate: DVec3::Z,
    });
    let mut case = Case::new(PLAIN);
    case.conditions = vec![
        (Place::Side(0), moves(turning)),
        (Place::Side(1), moves(Motion::Still)),
        (Place::Side(4), Condition::Symmetry),
        (Place::Side(5), Condition::Symmetry),
    ];
    let flow = ran(&mesh, &case);
    let of = |k: u8| flow.force(|p| p == Place::Side(k), DVec3::ZERO);
    let whole = TAU / ANGLE / 0.1;
    let torque = of(0).moment.z.abs() * whole;
    assert!((torque / (16.0 * PI / 3.0) - 1.0).abs() < 0.006, "{torque}");
    let torque = of(1).moment.z.abs() * whole;
    assert!((torque / (16.0 * PI / 3.0) - 1.0).abs() < 0.006, "{torque}");
    let on = |k: u8| {
        let own = flow.walls.iter().filter(|w| w.place == Place::Side(k));
        let (sum, count) = own.fold((0.0, 0), |(s, n), w| (s + w.pressure, n + 1));
        sum / f64::from(count)
    };
    let rises = on(1) - on(0);
    assert!((rises / 0.217_203 - 1.0).abs() < 0.04, "{rises}");
}

/// A square whose lid moves: on a slab the same as in a room one cube thick between mirrors.
#[test]
fn a_slab_is_a_room_one_cube_thick() {
    let room = |high: f64| Room::Box {
        low: DVec3::ZERO,
        high: DVec3::new(1.0, 1.0, high),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let size = 1.0 / 16.0;
    let slab = Fineness {
        slab: Some(Slab {
            axis: 2,
            low: 3.0,
            high: 3.0 + size,
        }),
        ..Fineness::even(size)
    };
    let mut case = Case::new(Fluid {
        viscosity: 0.01,
        ..PLAIN
    });
    case.conditions = vec![
        (Place::Side(3), moves(Motion::Sliding(DVec3::X))),
        (Place::Side(4), Condition::Symmetry),
        (Place::Side(5), Condition::Symmetry),
    ];
    let still = [0, 1, 2].map(|k| (Place::Side(k), moves(Motion::Still)));
    case.conditions.extend(still);
    let of = |room: Room, fine: Fineness| {
        let mesh = build(&NoWalls, &room, &fine, &|| false).unwrap().mesh;
        assert_eq!(mesh.fluid, 256);
        ran(&mesh, &case).velocity
    };
    // The room is deeper than the slab, which takes a part of it.
    let flat = of(room(8.0), slab);
    let cubes = of(room(size), Fineness::even(size));
    for (a, b) in flat.iter().zip(&cubes) {
        assert!((*a - *b).length() < 1e-9, "{a} {b}");
    }
}
