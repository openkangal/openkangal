// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::solve::{Edges, Medium, Slopes};
use crate::{blocks, Case, Condition, Fluid, Place, Wall};
use glam::DVec3;

/// The parts in five by five by five cells between two walls, whose fluid moves as told.
fn of(speed: impl Fn(DVec3) -> DVec3, reach: Reach) -> Vec<f64> {
    let mesh = blocks([5, 5, 5], [true, false, true], |p| p);
    let still = || Condition::Wall(Wall::default());
    let case = (Case::new(Fluid::WATER))
        .with(Place::Side(2), still())
        .with(Place::Side(3), still());
    let cells = Cells::fluid(&mesh);
    let edges = Edges::new(&mesh, &cells, &case).unwrap();
    let medium = Medium::even(&cells, &case.fluid);
    let mut s = State::at_rest(&cells, &edges, &medium);
    (s.u.iter_mut().zip(cells.centre)).for_each(|(u, at)| *u = speed(*at));
    for (at, b) in s.u_at.iter_mut().zip(&cells.bounds) {
        *at = speed(cells.centre[b.cell as usize] + b.offset);
    }
    let turn = Slopes::new(&cells, &edges).velocity(&cells, &s);
    parts(&cells, &edges, &s, &turn, reach)
}

#[test]
fn an_even_change_counts_whole() {
    for reach in [Reach::TURBULENT, Reach::LAMINAR] {
        let parts = of(|p| DVec3::new(3.0 * p.y, 0.0, -p.y), reach);
        assert!(parts.iter().all(|p| *p == 1.0), "{parts:?}");
    }
}

#[test]
fn a_cell_faster_than_all_around_it_is_not_carried_on() {
    // The cell in the first row at the wall, in the middle of it.
    let at = DVec3::new(0.5, 0.1, 0.5);
    let speed = |p: DVec3| DVec3::X * if p.distance(at) < 0.05 { 10.0 } else { 0.2 };
    for reach in [Reach::TURBULENT, Reach::LAMINAR] {
        let parts = of(speed, reach);
        let fast = 2 + 5 * 5 * 2;
        assert!(parts[fast] < 0.01, "{}", parts[fast]);
        // Far from it all counts.
        assert_eq!(parts[2 + 5 * 3], 1.0);
    }
}

#[test]
fn the_part_grows_without_a_step() {
    assert_eq!(smooth(0.0), 0.0);
    assert!((smooth(ENOUGH - 1e-6) - 1.0).abs() < 1e-9);
    assert_eq!(smooth(7.0), 1.0);
}

/// Those of the pressure, with `slope` as its gradient everywhere.
fn of_pressure(p: impl Fn(DVec3) -> f64, slope: DVec3, reach: Reach) -> Vec<f64> {
    let mesh = blocks([5, 5, 5], [true, false, true], |p| p);
    let still = || Condition::Wall(Wall::default());
    let case = (Case::new(Fluid::WATER))
        .with(Place::Side(2), still())
        .with(Place::Side(3), still());
    let cells = Cells::fluid(&mesh);
    let edges = Edges::new(&mesh, &cells, &case).unwrap();
    let p: Vec<f64> = cells.centre.iter().map(|at| p(*at)).collect();
    pressed(&cells, &edges, &p, &vec![slope; p.len()], reach)
}

#[test]
fn a_pressure_above_all_around_it_does_not_rise_on() {
    let at = DVec3::new(0.5, 0.1, 0.5);
    let up = DVec3::NEG_Y * 100.0;
    for reach in [Reach::TURBULENT, Reach::LAMINAR] {
        let even = of_pressure(|p| p.dot(up), up, reach);
        assert!(even.iter().all(|p| *p == 1.0), "{even:?}");
        // The cell in the first row at the wall, in the middle of it, stands out.
        let high = |p: DVec3| if p.distance(at) < 0.05 { 10.0 } else { 0.0 };
        let parts = of_pressure(high, DVec3::X * 200.0, reach);
        assert!(parts[2 + 5 * 5 * 2] < 0.1, "{}", parts[2 + 5 * 5 * 2]);
        // Away from the walls nothing is held.
        assert_eq!(parts[2 + 5 * 2 + 5 * 5 * 2], 1.0);
    }
}
