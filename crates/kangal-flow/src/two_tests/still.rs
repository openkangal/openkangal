// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands still stays so, weighs what it weighs, and nothing is lost.

use super::*;
use crate::{Bore, Rod};

/// A round vessel lying on its side: walls cut the cells, and those at the walls are halved.
fn lying(at_walls: u32) -> Mesh {
    let walls: Vec<Box<dyn Walls>> = vec![Box::new(Bore(Rod {
        through: DVec3::new(0.0, 0.003, 0.002),
        along: DVec3::X,
        radius: 0.05,
        face: 7,
    }))];
    let room = Room::Box {
        low: DVec3::new(0.0, -0.06, -0.06),
        high: DVec3::new(0.02, 0.06, 0.06),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let fine = Fineness {
        at_walls,
        ..Fineness::even(0.008)
    };
    build(&Joined(walls), &room, &fine, &|| false).unwrap().mesh
}

#[test]
fn still_water_stays_still_on_cut_and_halved_cells() {
    for at_walls in [0, 1] {
        let mesh = lying(at_walls);
        let mut case = water(vec![below(0.0137)]);
        case.sticks = true;
        let out = run(
            &mesh,
            &case,
            Runs {
                time: 0.3,
                ..Runs::default()
            },
        );
        let last = out.samples.last().unwrap();
        assert!(last.fastest < 1e-5, "{at_walls}: {} m/s", last.fastest);
        let highest = last.highest.unwrap();
        assert!((highest - 0.0137).abs() < 1e-7, "{highest}");
        // The vessel bears the weight of the water, and that of the air.
        let bears = last.pushes.iter().find(|p| p.place == Place::Wall(7));
        let force = bears.unwrap().force;
        let gas: f64 = mesh.volume.iter().sum::<f64>() - last.liquid;
        let weight = G * (last.liquid * 998.2 + gas * 1.204);
        assert!(
            (force.z / -weight - 1.0).abs() < 0.01 && force.y.abs() < 0.01 * weight,
            "{force} {weight}"
        );
    }
}

/// Water and gas of the same mean height, one jumping over the other: every litre stays.
#[test]
fn no_volume_is_lost_and_no_cell_is_overfull() {
    let (_, out) = splash();
    assert!(out.lost < 1e-10, "{}", out.lost);
    assert!(out.beyond < 1e-4, "{}", out.beyond);
    let liquid = out.samples[0].liquid;
    assert!(
        (liquid / (0.1 * 0.15 * 0.01) - 1.0).abs() < 1e-9,
        "{liquid}"
    );
}

/// A column of water falls over in a box.
fn splash() -> (Mesh, crate::two::TwoFlow) {
    let mesh = box_of([30, 1, 20], DVec3::new(0.3, 0.01, 0.2));
    let column = Filled::Inside(crate::Shape::Box {
        low: DVec3::splat(-1.0),
        high: DVec3::new(0.1, 1.0, 0.15),
    });
    let out = run(&mesh, &water(vec![column]), Runs::default());
    (mesh, out)
}

/// A splash may be fast, but all of it together has no more energy than at the start.
#[test]
#[ignore = "known fault: a splash gains half a per cent of energy"]
fn a_splash_gains_no_energy() {
    let (mesh, out) = splash();
    let energy = |m: &crate::two::Moment| -> f64 {
        let cells = mesh.volume.iter().zip(&mesh.centre).enumerate();
        let of = |(c, (v, at)): (usize, (&f64, &DVec3))| {
            let share = f64::from(m.share[c]);
            let speed = DVec3::from(m.velocity[c].map(f64::from));
            let mass = v * (998.2 * share + 1.204 * (1.0 - share));
            mass * (G * at.z + 0.5 * speed.length_squared())
        };
        cells.map(of).sum()
    };
    let first = energy(&out.moments[0]);
    // The water in a cell counts at the middle of the cell. In one that is partly filled it lies
    // lower, by dz (1 - share) / 2: for each surface of the whole length that is too much by up
    // to dz² / 8. The splash lies in two layers, the start fills whole cells.
    let counted = 2.0 * G * 998.2 * 0.3 * 0.01 * 0.01f64.powi(2) / 8.0 / first;
    for m in &out.moments {
        assert!(
            energy(m) < (1.005 + counted) * first,
            "{} s: {}",
            m.time,
            energy(m) / first
        );
    }
}

/// What is not to be computed is refused by name.
#[test]
fn a_room_that_cannot_take_what_enters_is_refused() {
    let mesh = box_of([4, 1, 4], DVec3::ONE);
    let mut case = water(vec![below(0.5)]);
    let refused = |case: &TwoFluids| {
        solve_two(&mesh, case, &Runs::default(), &|| false, &mut |_| ()).unwrap_err()
    };
    let enters = End::Passes {
        volume: 0.1,
        liquid: 1.0,
        from: 0.0,
        to: 1.0,
    };
    case.ends = vec![(Place::Side(0), enters)];
    assert!(matches!(refused(&case), crate::FlowError::Unbalanced(_)));
    case.ends = vec![(Place::Wall(3), End::Open(0.0))];
    assert!(matches!(refused(&case), crate::FlowError::UnknownPlace(_)));
    case.ends.clear();
    case.gas.density = 2000.0;
    assert!(matches!(refused(&case), crate::FlowError::BadInput(_)));
    let _ = NoWalls;
}
