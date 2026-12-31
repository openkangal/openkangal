// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cells a result cares for, against a flow known in closed form
//! (docs/design/adjoint-flow.md, "Cells for one number").

use super::super::moved_tests::{exact, long_box};
use super::super::tests::{quiet, FLUID};
use super::super::{Goal, Movable};
use super::Weighed;
use crate::walls::{Ball, NoWalls};
use crate::{Case, Condition, Entering, Fineness, Fluid, Place, Room, Velocity, Wall};
use glam::DVec3;

/// The mean speed in a square duct of side 1 with viscosity 1 and a push of 1:
/// `(1 - 192/pi^5 sum tanh(m pi/2)/m^5) / 12` over the odd `m`.
const DUCT: f64 = 0.035_144_253_739;

/// On 8 by 8 cells the speed is 4.825e-4 too large and the mended one 2.141e-4 too small, and
/// the cells doubt 5.013e-4 of it: worked out with the same balances in a program of their own.
#[test]
fn a_duct_tells_how_far_off_its_cells_are() {
    let size = 1.0 / 8.0;
    let room = Room::Box {
        low: DVec3::ZERO,
        high: DVec3::new(2.0 * size, 1.0, 1.0),
        openings: Vec::new(),
        repeats: [true, false, false],
    };
    let mut case = Case::new(Fluid {
        density: 1.0,
        viscosity: 1.0,
        ..FLUID
    });
    for side in 2..6 {
        case = case.with(Place::Side(side), Condition::Wall(Wall::default()));
    }
    case.drive = DVec3::X;
    let fine = Fineness::even(size);
    let m = Movable::build(&NoWalls, &room, &fine, &|| false).unwrap();
    let new = m.halved(&NoWalls, &room, &fine, 2_000, &|| false).unwrap();
    assert_eq!((m.region.mesh.fluid, new.fluid), (128, 1024));
    let goal = Goal::MeanSpeed(DVec3::X);
    let ran = quiet(|w| m.weighed((&NoWalls, &new), &case, &exact(), &goal, w));
    let (change, weighed) = ran.unwrap();
    let off = [change.value - DUCT, weighed.mended - DUCT];
    println!("{off:?} {}", weighed.doubt());
    assert!((off[0] / 4.825e-4 - 1.0).abs() < 0.01);
    assert!((off[1] / -2.141e-4 - 1.0).abs() < 0.03);
    assert!((weighed.doubt() / 5.013e-4 - 1.0).abs() < 0.03);
    // Cells at the same place of the duct count alike, wherever they are along it.
    let at = |c: usize| m.region.mesh.centre[c];
    for a in 0..128 {
        for b in 0..a {
            let way = at(a) - at(b);
            if way.y.abs() + way.z.abs() < 1e-9 {
                let [x, y] = [a, b].map(|c| weighed.by_cell[c]);
                assert!((x - y).abs() < 1e-6 * weighed.doubt(), "{x} {y}");
            }
        }
    }
}

/// The drag of a ball in a slow stream cares for the cells about the ball, not for those of the
/// room.
#[test]
fn a_drag_cares_for_the_cells_about_the_ball() {
    let ball = Ball {
        centre: DVec3::new(0.013, 0.021, -0.017),
        radius: 0.5,
        face: 3,
    };
    let room = long_box(DVec3::splat(-2.0), DVec3::new(4.0, 2.0, 2.0));
    let fine = Fineness {
        at_walls: 1,
        ..Fineness::even(0.4)
    };
    let into = Condition::Velocity(Velocity::Vector(DVec3::X), Entering::default());
    let case = Case::new(FLUID).with(Place::Side(0), into).with(
        Place::Side(1),
        Condition::Pressure(0.0, Entering::default()),
    );
    let goal = Goal::Force {
        walls: vec![Place::Wall(3)],
        along: DVec3::X,
    };
    let m = Movable::build(&ball, &room, &fine, &|| false).unwrap();
    let new = m.halved(&ball, &room, &fine, 200_000, &|| false).unwrap();
    let ran = quiet(|w| m.weighed((&ball, &new), &case, &exact(), &goal, w));
    let (change, weighed) = ran.unwrap();
    println!("{} {} {}", change.value, weighed.mended, weighed.doubt());
    let worst = weighed.worst(&m.region.cubes, 0.0, usize::MAX);
    assert_eq!(worst.len(), m.region.mesh.fluid.div_ceil(8));
    let near = |c: &&usize| m.region.mesh.centre[**c].distance(ball.centre) < 1.3;
    let near = worst.iter().filter(near).count();
    assert!(2 * near > worst.len(), "{near} of {}", worst.len());
}

#[test]
fn the_worst_cells_come_first_and_as_many_as_may_be() {
    let mut by_cell = vec![0.0; 24];
    (by_cell[3], by_cell[7], by_cell[9], by_cell[20]) = (1.0, 4.0, 4.0, 2.0);
    let w = Weighed {
        mended: 0.0,
        by_cell,
    };
    let mut cubes = vec![1.0; 24];
    assert_eq!(w.worst(&cubes, 0.5, 100), [7, 9, 20]);
    // Each brings seven more.
    assert_eq!(w.worst(&cubes, 0.5, 14), [7, 9]);
    cubes[7] = 0.5;
    assert_eq!(w.worst(&cubes, 0.5, 100), [9, 20, 3]);
}
