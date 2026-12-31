// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gases in parts as they come, in the units and at the sizes of real ones.

use super::*;
use crate::{build, Fineness, Nearest, Place, Room, Walls};
use glam::DVec3;

/// A plate square to x with a sharp round hole: from 0 to `thick`, m.
struct Vent {
    thick: f64,
    radius: f64,
}

impl Walls for Vent {
    fn nearest(&self, p: DVec3) -> Nearest {
        let before = p.x < 0.5 * self.thick;
        let plate = if before { -p.x } else { p.x - self.thick };
        let out = p.with_x(0.0);
        let hole = self.radius - out.length();
        if plate > hole {
            let x = if before { 0.0 } else { self.thick };
            Nearest {
                distance: plate,
                point: p.with_x(x),
                face: 1,
            }
        } else {
            let unit = out.try_normalize().unwrap_or(DVec3::Y);
            Nearest {
                distance: hole,
                point: p + unit * hole,
                face: 2,
            }
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        let far = DVec3::splat(1.0);
        (-far, far)
    }
}

/// Air of 5 bar leaves a vessel through a hole of 5 mm in a wall of 3 mm; a quarter
/// of it. Behind the sharp edge the stream is narrower than the hole: measured
/// holes let through some 0.75 to 0.9 of what the formula of the throat gives.
#[test]
#[ignore = "minutes"]
fn a_vent_chokes() {
    let vent = Vent {
        thick: 3e-3,
        radius: 2.5e-3,
    };
    for size in [1.6e-3, 0.8e-3] {
        let room = Room::Box {
            low: DVec3::new(-0.012, 0.0, 0.0),
            high: DVec3::new(0.02, 0.01, 0.01),
            openings: Vec::new(),
            repeats: [false; 3],
        };
        let fine = Fineness {
            at_walls: 1,
            finer: vec![(
                DVec3::new(-0.003, 0.0, 0.0),
                DVec3::new(0.008, 0.004, 0.004),
                1,
            )],
            ..Fineness::even(size)
        };
        let mesh = build(&vent, &room, &fine, &|| false).unwrap().mesh;
        let warm = GasEntering::at(300.0);
        let mut case = GasCase::new(Gas::AIR)
            .with(Place::Side(0), GasCondition::Total(5e5, None, warm))
            .with(Place::Side(1), GasCondition::Pressure(1e5, warm));
        case.turbulence = Turbulence::Sst;
        let options = Options {
            rounds: 4000,
            tolerance: 1e-4,
            ..Options::default()
        };
        let mut watch = Watch {
            stopped: &|| false,
            round: &mut |_| {},
        };
        let flow = solve_gas(&mesh, &case, &options, &mut watch).unwrap();
        let hole = 0.25 * std::f64::consts::PI * vent.radius * vent.radius;
        let most = hole * hand::choked_flow(1.4, 287.05, 5e5, 300.0);
        let through = flow.opening(Place::Side(0)).unwrap().mass_flow / most;
        let last = flow.rounds.last().unwrap();
        println!(
            "VENT {size}: {} cells, {} rounds, {:.1e} {:.1e} {:.1e}, {through:.4} of the formula, mass {:.1e}, fastest {:.0}",
            mesh.cells(), last.round, last.mass, last.momentum, last.energy, flow.mass_error, last.fastest
        );
        assert!((0.75..0.9).contains(&through), "{through}");
        assert!(flow.mass_error.abs() < 0.01);
    }
}
