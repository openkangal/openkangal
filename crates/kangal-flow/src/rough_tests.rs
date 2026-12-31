// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts as they come, at sizes of cells nobody chose with care: every one has to
//! settle and to balance.

use crate::{
    solve, Case, Condition, Entering, Fluid, Heat, Mesh, Options, Place, Velocity, Wall, WallHeat,
};
use glam::DVec3;

/// Whether it settles. `enough`: forces that do not balance, over those at work,
/// that will do when the rounds are over; zero: it has to finish.
fn holds(name: &str, mesh: &Mesh, case: &Case, enough: f64) -> bool {
    let options = Options {
        rounds: 1500,
        ..Options::default()
    };
    let mut watch = crate::Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let f = match solve(mesh, case, &options, &mut watch) {
        Ok(f) => f,
        Err(e) => {
            println!("ROUGH {name}: {e}");
            return false;
        }
    };
    let q = f.quality(&mesh.volume, case.turbulence);
    println!(
        "ROUGH {name}: {} cells, {} rounds, mass {:.1e}, momentum {:.1e}, heat {:.1e} W, {:?} {:?}",
        mesh.cells(),
        f.rounds.len(),
        f.mass_error,
        q.momentum,
        f.heat_error,
        q.verdict,
        f.openings.iter().map(|o| o.pressure).collect::<Vec<_>>()
    );
    (f.converged || q.momentum < enough) && f.mass_error.abs() < 1e-6
}

#[test]
#[ignore = "minutes"]
fn flow_in_bores_settles() {
    let mut all = true;
    let oil = Fluid {
        density: 870.0,
        viscosity: 0.05,
        ..Fluid::WATER
    };
    for size in [1.7e-3, 1.25e-3, 1e-3, 0.8e-3] {
        let room = crate::samples::Bores::room();
        let fine = crate::Fineness::even(size);
        let built = crate::build(&crate::samples::Bores, &room, &fine, &|| false);
        let mesh = built.unwrap().mesh;
        for (name, fluid, turbulent) in [("oil", oil, false), ("water", Fluid::WATER, true)] {
            let enters = Entering {
                temperature: 20.0,
                ..Entering::default()
            };
            let mut case = Case::new(fluid)
                .with(Place::Opening(0), Condition::VolumeFlow(1e-4, enters))
                .with(Place::Opening(1), Condition::Pressure(0.0, enters))
                .with(Place::Opening(2), Condition::Pressure(0.0, enters))
                .with(
                    Place::Wall(1),
                    Condition::Wall(Wall {
                        heat: WallHeat::Temperature(60.0),
                        ..Wall::default()
                    }),
                );
            case.heat = Heat::Carried;
            if turbulent {
                case.turbulence = crate::Turbulence::Sst;
            }
            // The eddy behind the sharp edge of a branch still moves a little.
            let enough = if turbulent { 0.02 } else { 0.0 };
            all &= holds(&format!("bores {size} {name}"), &mesh, &case, enough);
        }
    }
    assert!(all);
}

/// Air at 10 m/s round a sharp block, off the lines of the cells.
#[test]
#[ignore = "minutes"]
fn air_round_a_block_settles() {
    let mut all = true;
    for size in [0.031, 0.02] {
        let block = crate::Block {
            low: DVec3::new(-0.083, -0.047, -0.052),
            high: DVec3::new(0.071, 0.038, 0.061),
            face: 0,
        };
        let room = crate::Room::Box {
            low: DVec3::new(-0.5, -0.4, -0.4),
            high: DVec3::new(0.9, 0.4, 0.4),
            openings: Vec::new(),
            repeats: [false; 3],
        };
        let fine = crate::Fineness {
            at_walls: 1,
            ..crate::Fineness::even(size)
        };
        let mesh = crate::build(&block, &room, &fine, &|| false).unwrap().mesh;
        let stream = Condition::Velocity(Velocity::Vector(DVec3::X * 10.0), Entering::default());
        let mut case = Case::new(Fluid::AIR).with(Place::Side(0), stream).with(
            Place::Side(1),
            Condition::Pressure(0.0, Entering::default()),
        );
        case.turbulence = crate::Turbulence::Sst;
        all &= holds(&format!("block {size}"), &mesh, &case, 0.0);
    }
    assert!(all);
}
