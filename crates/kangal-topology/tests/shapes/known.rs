// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shapes with known values.

use crate::sheet::{force, run, sheet, stiffest};
use glam::DVec3;
use kangal_topology::hand::{round_a_disc, two_bars};
use kangal_topology::{Cell, Run, Shape};

/// Half of a beam on two supports with the load in its middle, as in
/// Andreassen, Clausen, Schevenels, Lazarov and Sigmund, "Efficient topology
/// optimization in MATLAB using 88 lines of code" (2011), figure 3: 60 × 20
/// elements, half the volume, penalty 3, a density filter of 2.4 elements;
/// their compliance is 233.71. The sheet's equations are the same ones, so
/// is the result.
#[test]
fn the_beam_on_two_supports_has_the_published_compliance() {
    let mut p = sheet(60, 20, 1.0);
    p.model.hold_where(|p| p.x == 0.0, [true, false, false]);
    p.model
        .hold_where(|p| p.x == 60.0 && p.y == 0.0, [false, true, false]);
    p.loads = vec![force(&p, |x, y| x == 0.0 && y == 20.0, DVec3::NEG_Y)];
    p.shape = Shape {
        crisp: false,
        ..Shape::new(2.4)
    };
    p.run = Run {
        rounds: 2000,
        soft: 1e-9,
        residual: 1e-8,
        ..Run::default()
    };
    let o = run(&p);
    assert!(o.settled);
    assert!((o.volume - 0.5).abs() < 1e-4);
    assert!(
        (o.compliance[0] / 233.71 - 1.0).abs() < 0.002,
        "{:?}",
        o.compliance
    );
}

/// The same beam with clear edges: hardly any half-filled voxels, and
/// stiffer than the blurred one at the same volume.
#[test]
fn clear_edges_leave_no_grey() {
    let mut p = sheet(90, 30, 1.0);
    p.model.hold_where(|p| p.x == 0.0, [true, false, false]);
    p.model
        .hold_where(|p| p.x == 90.0 && p.y == 0.0, [false, true, false]);
    p.loads = vec![force(&p, |x, y| x == 0.0 && y == 30.0, DVec3::NEG_Y)];
    let o = run(&p);
    assert!((o.volume - 0.5).abs() < 0.005, "{}", o.volume);
    assert!(o.undecided < 0.08, "{}", o.undecided);
    // The published ones for this shape: 216 to 238 with grey edges.
    assert!(
        (185.0..225.0).contains(&o.compliance[0]),
        "{:?}",
        o.compliance
    );
}

/// A force beside a wall is best carried by two bars at 45 degrees. All bars
/// of a least structure carry the same stress, so its compliance is
/// `(Σ force · length)² / (E V)`, here `(2 F L)² / (E V)` (Michell 1904; for
/// thin bars). The sheet cannot be better, and a little worse as its bars
/// have a width.
#[test]
fn two_bars_carry_a_force_beside_a_wall() {
    let mut p = sheet(40, 96, 1.0);
    p.model.hold_where(|p| p.x == 0.0, [true, true, false]);
    p.loads = vec![force(
        &p,
        |x, y| x == 40.0 && (y - 48.0).abs() < 1.5,
        DVec3::NEG_Y,
    )];
    p.goal = stiffest(0.12);
    let o = run(&p);
    let volume = o.volume * 40.0 * 96.0;
    let theory = two_bars(1.0, 40.0, 1.0, volume);
    let worse = o.compliance[0] / theory;
    println!("{worse} times the least structure");
    assert!((1.0..1.25).contains(&worse), "{worse}");
    // The bars are where the lines at 45 degrees are, in the middle column.
    let column: Vec<usize> = (0..96)
        .filter(|j| o.density.get([20, *j, 0]) > 0.5)
        .collect();
    let (low, high): (Vec<usize>, Vec<usize>) = column.iter().partition(|j| **j < 48);
    let middle = |v: &[usize]| v.iter().sum::<usize>() as f64 / v.len() as f64 + 0.5;
    assert!((middle(&low) - 28.5).abs() < 2.5, "{}", middle(&low));
    assert!((middle(&high) - 67.5).abs() < 2.5, "{}", middle(&high));
}

/// A force at a distance `L` from a fixed disc of radius `r` across the line
/// to it: Michell's net of spirals has `Σ force · length = 2 F L ln(L / r)`.
#[test]
fn spirals_carry_a_force_round_a_disc() {
    let (high, radius, reach) = (100, 12.0, 80.0);
    let mut p = sheet(100, high, 1.0);
    let middle = DVec3::new(10.0, 50.0, 0.0);
    let from = |v: DVec3| DVec3::new(v.x - middle.x, v.y - middle.y, 0.0).length();
    let frame = p.model.frame;
    for (e, c) in p.cells.iter_mut().enumerate() {
        if from(frame.centre(frame.cube(e))) < radius {
            *c = Cell::Kept;
        }
    }
    p.model
        .hold_where(|v| from(v) <= radius, [true, true, false]);
    let at = middle.x + reach;
    p.loads = vec![force(
        &p,
        |x, y| x == at && (y - 50.0).abs() < 1.5,
        DVec3::NEG_Y,
    )];
    p.goal = stiffest(0.25);
    let o = run(&p);
    // Only what is outside the disc bears.
    let disc = p.cells.iter().filter(|c| **c == Cell::Kept).count() as f64;
    let volume = o.volume * 1e4 - disc;
    let theory = round_a_disc(1.0, reach, radius, 1.0, volume);
    let worse = o.compliance[0] / theory;
    println!("{worse} times Michell's net");
    assert!((0.97..1.3).contains(&worse), "{worse}");
}
