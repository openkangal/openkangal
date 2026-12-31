// SPDX-License-Identifier: AGPL-3.0-or-later
//! Discs of blades against numbers worked out by rings with 240 of them
//! (docs/design/flow-case.md, "Bladed discs").

use super::*;
use crate::scheme::Cells;
use crate::{
    blocks, solve, Case, Condition, Entering, Fluid, Mesh, Motion, Options, Place, Velocity, Wall,
    Watch,
};

/// Two blades from 0.1 to 0.5 m with a pitch of 0.45 m that turn 40 times a second.
fn propeller() -> BladedDisc {
    let station = |k: usize| {
        let radius = 0.1 + 0.4 * k as f64 / 200.0;
        Station {
            radius,
            chord: 0.06 * (1.0 - radius),
            angle: (0.45 / (TAU * radius)).atan(),
        }
    };
    BladedDisc {
        middle: DVec3::ZERO,
        toward: DVec3::X,
        turns: TAU * 40.0,
        blades: 2,
        thickness: 0.15,
        stations: (0..=200).map(station).collect(),
        foil: Foil {
            slope: TAU,
            none: 0.0,
            most: 100.0,
            drag: 0.01,
            grows: 0.02,
        },
        tip_loss: true,
        turned: 0.0,
        held: None,
    }
}

#[test]
fn rings_give_what_was_worked_out() {
    let disc = propeller();
    disc.check().unwrap();
    let all = by_rings(&disc, 10.0, 1.2, 0.0, 240);
    assert!((all.thrust / 46.3565 - 1.0).abs() < 1e-3, "{all:?}");
    assert!((all.moment / 2.743_04 - 1.0).abs() < 1e-3, "{all:?}");
    let part = all.thrust * 10.0 / (all.moment * disc.turns);
    assert!((part - 0.672_42).abs() < 1e-3);
    let whole = BladedDisc {
        tip_loss: false,
        ..disc.clone()
    };
    let all = by_rings(&whole, 10.0, 1.2, 0.0, 240);
    assert!(
        (all.thrust / 48.3253 - 1.0).abs() < 1e-3 && (all.moment / 2.801_31 - 1.0).abs() < 1e-3
    );
    let (turned, all) = held_by_rings(&disc, 10.0, 1.2, 30.0, 240).unwrap();
    assert!((turned.to_degrees() + 1.829_15).abs() < 2e-3, "{turned}");
    assert!((all.moment / 1.836_15 - 1.0).abs() < 1e-3);
}

/// Beyond the largest lift the numbers stay and it is said.
#[test]
fn a_blade_that_stalls_is_told() {
    let foil = Foil {
        slope: 6.0,
        none: -0.05,
        most: 1.2,
        drag: 0.01,
        grows: 0.0,
    };
    let (lift, _, beyond) = foil.at(0.1);
    assert!((lift - 0.9).abs() < 1e-12 && !beyond);
    let (lift, _, beyond) = foil.at(0.5);
    assert!((lift - 1.2).abs() < 1e-12 && beyond);
}

fn room() -> Mesh {
    blocks([24, 24, 24], [false; 3], |p| (p - DVec3::splat(0.5)) * 1.2)
}

/// In an even flow the cells together get what the rings of the disc say, whichever way it
/// turns, and nothing to the side.
#[test]
fn the_cells_get_the_whole_push() {
    let mesh = room();
    let cells = Cells::fluid(&mesh);
    let u = vec![DVec3::X * 12.0; mesh.fluid];
    let density = vec![1.2; mesh.fluid];
    for turns in [TAU * 40.0, -TAU * 40.0] {
        let disc = BladedDisc {
            turns,
            ..propeller()
        };
        let mut rotors = Rotors::new(&cells, std::slice::from_ref(&disc));
        assert!(!rotors.is_lost());
        rotors.follow(&u, &density);
        let seen = rotors.seen(&u)[0];
        let (mut thrust, mut moment) = (0.0, 0.0);
        let n = 400;
        for i in 0..n {
            let r = 0.1 + 0.4 * (i as f64 + 0.5) / n as f64;
            let area = TAU * r * 0.4 / n as f64;
            let l = disc.load(r, [12.0, 0.0], 1.2, 0.0);
            thrust += area * l.through;
            moment += area * l.around * r;
        }
        assert!(
            (seen.thrust / thrust - 1.0).abs() < 0.03,
            "{seen:?} {thrust}"
        );
        assert!(
            (seen.moment / moment - 1.0).abs() < 0.03,
            "{seen:?} {moment}"
        );
        assert!((seen.through - 12.0).abs() < 1e-9);
        let mut force = vec![DVec3::ZERO; mesh.fluid];
        rotors.push(&mesh.volume, &mut force);
        let (mut sum, mut round) = (DVec3::ZERO, 0.0);
        for (c, f) in force.iter().enumerate() {
            let own = *f * mesh.volume[c];
            sum += own;
            round += mesh.centre[c].cross(own).x;
        }
        assert!((sum.x / seen.thrust - 1.0).abs() < 1e-9);
        assert!(sum.y.abs() + sum.z.abs() < 1e-6 * sum.x);
        assert!(round * turns > 0.0 && (round.abs() / seen.moment - 1.0).abs() < 0.03);
    }
}

/// In a duct the blades are turned until they push what is held, and the pressure behind the
/// disc is higher by about that over the area of the duct.
#[test]
fn a_disc_is_held_at_its_thrust() {
    let mesh = room();
    let slips = Wall {
        motion: Motion::Slip,
        ..Wall::default()
    };
    let stream = Velocity::Vector(DVec3::X * 10.0);
    let mut case = Case::new(Fluid {
        density: 1.2,
        viscosity: 0.05,
        ..Fluid::AIR
    })
    .with(
        Place::Side(0),
        Condition::Velocity(stream, Entering::default()),
    )
    .with(
        Place::Side(1),
        Condition::Pressure(0.0, Entering::default()),
    );
    for side in 2..6 {
        case = case.with(Place::Side(side), Condition::Wall(slips.clone()));
    }
    case.rotors = vec![BladedDisc {
        held: Some(30.0),
        ..propeller()
    }];
    let options = Options {
        rounds: 1500,
        ..Options::default()
    };
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let flow = solve(&mesh, &case, &options, &mut watch).unwrap();
    assert!(flow.converged, "{:?}", flow.rounds.last());
    let seen = flow.discs[0];
    println!("{seen:?}");
    assert!((seen.thrust / 30.0 - 1.0).abs() < 2e-3);
    assert!((seen.power / (seen.moment * TAU * 40.0) - 1.0).abs() < 1e-12);
    // Continuity holds the mean speed in the duct; in the disc it is a little higher.
    assert!(seen.through > 10.0 && seen.through < 14.0);
    let before = flow.opening(Place::Side(0)).unwrap();
    let area = 1.2 * 1.2;
    let rise = -before.pressure * area;
    assert!((rise / 30.0 - 1.0).abs() < 0.15, "{rise}");
}
