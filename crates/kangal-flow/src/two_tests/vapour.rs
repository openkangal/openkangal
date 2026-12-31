// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cavitation in a sharp-edged slot.

use super::*;
use crate::two::{solve_cavity, Bubbles, Cavity, CavityFlow, Passage, Rounds};
use crate::Block;

/// Half of a slot 2 mm high and 8 mm long in the middle of a channel four times as high.
const HALF: f64 = 1e-3;
const DEEP: f64 = 2.5e-4;
/// The part of a slot a jet fills behind a sharp edge when the channel before it is four times
/// as high: plane potential flow with a free jet (von Mises 1917).
const JET: f64 = 0.622;

fn slot() -> Mesh {
    let wall = Block {
        low: DVec3::new(6e-3, HALF, -1.0),
        high: DVec3::new(14e-3, 1.0, 1.0),
        face: 0,
    };
    let room = Room::Box {
        low: DVec3::ZERO,
        high: DVec3::new(24e-3, 4.0 * HALF, DEEP),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let fine = Fineness {
        finer: vec![(
            DVec3::new(5e-3, 0.0, -1.0),
            DVec3::new(15e-3, 1.5e-3, 1.0),
            1,
        )],
        keep: [false, false, true],
        ..Fineness::even(DEEP)
    };
    build(&wall, &room, &fine, &|| false).unwrap().mesh
}

fn through(mesh: &Mesh, before: f64, behind: f64) -> CavityFlow {
    let case = Cavity {
        liquid: Matter::WATER,
        vapour: Matter {
            density: 0.0173,
            viscosity: 9.7e-6,
        },
        boils: 2339.0,
        bubbles: Bubbles::default(),
        ends: vec![
            (Place::Side(0), Passage::Pressure(before)),
            (Place::Side(1), Passage::Pressure(behind)),
        ],
        sticks: true,
        eddies: Some(0.09 * HALF),
    };
    solve_cavity(mesh, &case, &Rounds::default(), &|| false, &mut |_| ()).unwrap()
}

/// What passes over what would without contraction and loss, `Cd`.
fn coefficient(f: &CavityFlow, before: f64, behind: f64) -> f64 {
    let own = f.through.iter().find(|t| t.place == Place::Side(0));
    let whole = HALF * DEEP * (2.0 * 998.2 * (before - behind)).sqrt();
    own.unwrap().mass / whole
}

/// A slot that cavitates passes `Cc √((p1 - pv) / (p1 - p2))` (Nurick 1976), whatever stands
/// behind it.
#[test]
#[ignore = "minutes"]
fn a_slot_that_cavitates_passes_no_more_than_its_jet() {
    let mesh = slot();
    let before = 1e6;
    let told = |behind: f64| JET * ((before - 2339.0) / (before - behind)).sqrt();
    let mut masses = Vec::new();
    for behind in [2e5, 1e5] {
        let f = through(&mesh, before, behind);
        let cd = coefficient(&f, before, behind);
        println!(
            "{behind}: Cd {cd} of {}, vapour {:.2} mm³, stands {}, swings {}, {} steps",
            told(behind),
            1e9 * f.volume,
            f.stands,
            f.swings,
            f.steps
        );
        assert!((cd / told(behind) - 1.0).abs() < 0.06, "{cd}");
        assert!(f.vapour.iter().any(|v| *v > 0.5));
        let out: f64 = f.through.iter().map(|t| t.mass).sum();
        let whole = f.through[0].mass.abs();
        assert!(out.abs() < 0.03 * whole, "{out} of {whole}");
        masses.push(whole);
    }
    assert!((masses[1] / masses[0] - 1.0).abs() < 0.03, "{masses:?}");
}

/// Under a high pressure behind no vapour comes, and more passes than in the jet, for it lies
/// on the walls again before the end.
#[test]
fn a_slot_with_pressure_behind_does_not_cavitate() {
    let (mesh, before, behind) = (slot(), 1e6, 8e5);
    let f = through(&mesh, before, behind);
    let cd = coefficient(&f, before, behind);
    println!("{behind}: Cd {cd}, vapour {}", 1e9 * f.volume);
    assert!(f.vapour.iter().all(|v| *v < 0.01));
    assert!((0.66..0.9).contains(&cd), "{cd}");
}
