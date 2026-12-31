// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound that strikes walls cut out of cells dies away. If a bore or a ball fed
//! it round after round, no such flow would come to rest.

use super::*;
use crate::{build, Ball, Bore, Fineness, Place, Rod, Room};
use glam::DVec3;

const AROUND: f64 = 101_325.0;
const WARM: f64 = 293.15;

fn settled(mesh: &Mesh, case: &GasCase) -> GasFlow {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let options = Options {
        rounds: 2500,
        ..Options::default()
    };
    let flow = solve_gas(mesh, case, &options, &mut watch).unwrap();
    assert!(flow.converged, "{:?}", flow.rounds.last());
    flow
}

/// A quarter of a bore of 10 mm, 60 mm long, in few cells.
fn bore() -> Mesh {
    let walls = Bore(Rod {
        through: DVec3::ZERO,
        along: DVec3::X,
        radius: 5e-3,
        face: 1,
    });
    let room = Room::Box {
        low: DVec3::ZERO,
        high: DVec3::new(0.06, 6e-3, 6e-3),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let fine = Fineness {
        in_gaps: 1,
        ..Fineness::even(3e-3)
    };
    build(&walls, &room, &fine, &|| false).unwrap().mesh
}

/// What passes the bore out of a reservoir of 4 bar over what its area could take, and how
/// fast the air leaves.
fn through(mesh: &Mesh, gas: Gas, behind: f64) -> (f64, f64) {
    let warm = GasEntering::at(WARM);
    let from = 3e5 + AROUND;
    let mut case = GasCase::new(gas)
        .with(Place::Side(0), GasCondition::Total(from, None, warm))
        .with(Place::Side(1), GasCondition::Pressure(behind, warm));
    if gas.viscosity > 0.0 {
        case.turbulence = Turbulence::Sst;
    }
    let flow = settled(mesh, &case);
    let (enters, leaves) = (flow.openings[0], flow.openings[1]);
    let off = leaves.mass_flow / enters.mass_flow + 1.0;
    assert!(off.abs() < 1e-3, "{off}");
    let ratio = gas.heat_ratio_at(WARM);
    let most = enters.area * hand::choked_flow(ratio, gas.gas_constant, from, WARM);
    (enters.mass_flow / most, leaves.mach)
}

#[test]
fn a_bore_chokes_and_comes_to_rest() {
    let mesh = bore();
    // Without friction all that the throat can take, at the speed of sound.
    let (part, mach) = through(&mesh, Gas::AIR.without_friction(), AROUND);
    assert!((part - 1.0).abs() < 1e-3, "{part}");
    assert!((mach - 1.0).abs() < 0.02, "{mach}");
    // Six bores of friction take 2 to 10 %.
    let (part, mach) = through(&mesh, Gas::AIR, AROUND);
    assert!((0.9..0.98).contains(&part), "{part}");
    assert!((mach - 1.0).abs() < 0.02, "{mach}");
}

#[test]
fn a_bore_that_does_not_choke_comes_to_rest() {
    let gas = Gas::AIR.without_friction();
    let behind = 3e5;
    let (part, mach) = through(&bore(), gas, behind);
    // The speed from the pressures alone, and what passes for it.
    let k = gas.heat_ratio_at(WARM);
    let over = ((3e5 + AROUND) / behind).powf((k - 1.0) / k);
    let fast = (2.0 / (k - 1.0) * (over - 1.0)).sqrt();
    let power = 0.5 * (k + 1.0) / (k - 1.0);
    let passes = fast * (0.5 * (k + 1.0) / over).powf(power);
    assert!((part / passes - 1.0).abs() < 1e-3, "{part} {passes}");
    assert!((mach / fast - 1.0).abs() < 5e-3, "{mach} {fast}");
}

/// A quarter of a ball in a stream at a tenth of the speed of sound: without friction
/// nothing pulls at it but what the few cells smear.
#[test]
fn a_slow_stream_round_a_ball_comes_to_rest() {
    let gas = Gas::AIR.without_friction();
    let radius = 5e-3;
    let ball = Ball {
        centre: DVec3::ZERO,
        radius,
        face: 1,
    };
    let room = Room::Box {
        low: DVec3::new(-0.03, 0.0, 0.0),
        high: DVec3::splat(0.03),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let fine = Fineness {
        at_walls: 2,
        ..Fineness::even(3.75e-3)
    };
    let mesh = build(&ball, &room, &fine, &|| false).unwrap().mesh;
    let speed = 0.1 * gas.sound(WARM);
    let stream = GasCondition::Stream(DVec3::X * speed, AROUND, GasEntering::at(WARM));
    let case = [0, 1, 3, 5].into_iter().fold(GasCase::new(gas), |c, side| {
        c.with(Place::Side(side), stream.clone())
    });
    let flow = settled(&mesh, &case);
    let pull: f64 = (flow.walls.iter())
        .filter(|w| w.place == Place::Wall(1))
        .map(|w| w.area.x * (w.pressure - AROUND))
        .sum();
    let density = AROUND / (gas.gas_constant * WARM);
    let shadow = 0.25 * std::f64::consts::PI * radius * radius;
    let drag = pull / (0.5 * density * speed * speed * shadow);
    assert!(drag.abs() < 0.2, "{drag}");
}
