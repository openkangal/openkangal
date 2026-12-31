// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stresses that go in the oven.

use super::never;
use crate::{build, Built, Grid, Material, Oven, Plan, PrintError, Stays};
use glam::DVec3;
use kangal_voxel::Frame;

const E: f64 = 110_000.0;
const POISSON: f64 = 0.3;
const EXPONENT: f64 = 3.6766;
/// MPa^-n in an hour at 800 K.
const RATE: f64 = 3.6e-10;

/// A slab 24 cubes long and wide whose middle is pulled alike along x and y.
fn slab(cell: f64, high: usize) -> (Grid, Built) {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell,
        dims: [24, 24, high],
    };
    let grid = Grid::of(frame, |_| 1.0);
    let strain = 500.0 * (1.0 - POISSON) / E;
    let plan = Plan {
        material: Material {
            young: E,
            poisson: POISSON,
            yields: None,
        },
        strain: [-strain, -strain, 0.0],
        keep: Vec::new(),
    };
    let built = build(&grid, &plan, &mut |_| {}, &never).unwrap();
    (grid, built)
}

/// Twice as fast 100 K hotter.
fn creeps(so_far: f64, stress: f64, kelvin: f64, hours: f64) -> f64 {
    let faster = 2f64.powf((kelvin - 800.0) / 100.0);
    so_far + RATE * faster * stress.powf(EXPONENT) * hours
}

fn oven(course: Vec<[f64; 2]>) -> Oven<'static> {
    Oven {
        course,
        creeps: &creeps,
        strength: None,
    }
}

/// Held at its size in both directions a unit of creep takes half as much
/// strain from each, so the stress falls by `E / (2 (1 - nu))` times the rate:
/// closed for a power law.
#[test]
fn a_held_slab_relaxes_as_the_closed_law_says() {
    let (grid, built) = slab(1.0, 2);
    let at = grid.frame.index([12, 12, 0]);
    let of = |b: &Built| f64::from(b.last.stress[at][0]);
    let begins = of(&built);
    assert!((begins / 500.0 - 1.0).abs() < 0.03, "{begins}");
    let hand = |hours: f64| {
        let power = 1.0 - EXPONENT;
        let loss = -power * E / (2.0 * (1.0 - POISSON)) * RATE * hours;
        (begins.powf(power) + loss).powf(1.0 / power)
    };
    let one = built.in_oven(&grid, &oven(vec![[0.0, 800.0], [1.0, 800.0]]), &never);
    let one = of(&one.unwrap());
    assert!(
        (one / hand(1.0) - 1.0).abs() < 0.03,
        "{one} for {}",
        hand(1.0)
    );
    assert!(one < 0.12 * begins);
    // An hour, and half an hour 100 K hotter, are two hours.
    let course = vec![[0.0, 800.0], [1.0, 800.0], [1.0, 900.0], [1.5, 900.0]];
    let two = of(&built.in_oven(&grid, &oven(course), &never).unwrap());
    assert!(
        (two / hand(2.0) - 1.0).abs() < 0.03,
        "{two} for {}",
        hand(2.0)
    );
}

/// Its stresses gone on the plate, a slab hardly moves when it is cut off;
/// cut off first, the oven does not bring back what it sprang. Against a
/// program of its own with the same cubes, solved directly: 0.10846 mm cold and
/// 0.00728 mm after the oven. With two cubes over the height, where the
/// stress at the free edges is read too roughly, a third stays (0.0466 of
/// 0.1502 mm for cubes of 1 mm; four of 0.5 mm there: 0.0134 of 0.2229).
#[test]
fn the_oven_helps_before_the_cut() {
    let (grid, built) = slab(0.5, 4);
    let long = oven(vec![[0.0, 1100.0], [10.0, 1100.0]]);
    let stays = Stays::At(
        (0..25)
            .flat_map(|j| [25 * j, 25 * j + 1, 25 * j + 2])
            .collect(),
    );
    let most = |all: &[DVec3]| all.iter().map(|m| m.length()).fold(0.0, f64::max);
    let cold = built.release(&grid, &stays, &never).unwrap();
    let before = built.in_oven(&grid, &long, &never).unwrap();
    let before = before.release(&grid, &stays, &never).unwrap();
    let after = cold.in_oven(&grid, &built, &stays, &long, &never).unwrap();
    let [cold, before, after] = [cold, before, after].map(|r| most(&r.sprung));
    assert!((cold / 0.108_463 - 1.0).abs() < 0.01, "{cold}");
    assert!((before / 0.007_279 - 1.0).abs() < 0.03, "{before}");
    assert_eq!(after, cold, "what it sprang by at the cut stays told");
}

#[test]
fn a_course_that_goes_back_is_refused() {
    let (grid, built) = slab(1.0, 2);
    let wrong = oven(vec![[1.0, 800.0], [0.0, 800.0]]);
    let got = built.in_oven(&grid, &wrong, &never).map(|_| ());
    assert_eq!(got, Err(PrintError::Value("the temperatures of the oven")));
}
