// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which cells are told to be crooked.

use super::*;
use crate::Place;

/// A cell as wide as one and as high as `high`, with its centre at `at`.
fn told_crooked(high: f64, at: f64) -> bool {
    let piece = |offset: f64, up: f64| Bound {
        cell: 0,
        place: Place::Wall(0),
        offset: DVec3::Y * offset,
        area: DVec3::Y * up,
    };
    let bounds = [piece(-at, -1.0), piece(high - at, 1.0)];
    crooked(&[high], &[], &bounds)[0]
}

#[test]
fn a_flat_cell_is_sound_and_one_with_its_centre_outside_is_not() {
    assert!(!told_crooked(1.0, 0.5));
    assert!(!told_crooked(1e-3, 0.5e-3));
    assert!(told_crooked(1.0, -0.01));
    assert!(told_crooked(1e-3, 1.01e-3));
}

/// A bent floor of radius one with cells of two degrees, 3500 times as long as high. The
/// distance from the floor rises by one: a gradient whose neighbours all count the same finds
/// hardly any of it.
#[test]
fn the_slope_in_flat_cells_round_a_bend_is_met() {
    let (turn, high) = (2f64.to_radians(), 1e-5);
    let mesh = crate::blocks([9, 3, 1], [false; 3], |p| {
        let (angle, r) = ((4.5 - 9.0 * p.x) * turn, 1.0 + 3.0 * high * p.y);
        DVec3::new(r * angle.sin(), r * angle.cos(), -0.03 * p.z)
    });
    let cells = Cells::fluid(&mesh);
    let above = |p: DVec3| p.truncate().length() - 1.0;
    let value: Vec<f64> = mesh.centre.iter().map(|c| above(*c)).collect();
    let at: Vec<f64> = mesh
        .bounds
        .iter()
        .map(|b| above(mesh.bound_centre(b)))
        .collect();
    let found = super::super::Gradient::new(&cells, vec![true; at.len()]).of(&cells, &value, &at);
    // The one in the middle.
    let middle = 9 + 4;
    let out = DVec3::new(mesh.centre[middle].x, mesh.centre[middle].y, 0.0).normalize();
    let slope = found[middle].dot(out);
    assert!((slope - 1.0).abs() < 1e-4, "{slope}");
}
