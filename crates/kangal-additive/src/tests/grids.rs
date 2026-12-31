// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part as cubes.

use super::{a_box, boxes};
use crate::{Grid, PrintError, State};
use glam::DVec3;

/// A foot with a ledge at half its height.
fn ledge() -> Vec<kangal_kernel::geom::Tri> {
    boxes(&[
        a_box([0.0, 0.0, 5.0], [4.0, 4.0, 10.0]),
        a_box([0.0, 0.0, 10.0], [12.0, 4.0, 12.0]),
    ])
}

#[test]
fn the_volume_of_the_cubes_is_that_of_the_part_whichever_way_up() {
    let whole = 4.0 * 4.0 * 5.0 + 12.0 * 4.0 * 2.0;
    for up in [DVec3::Z, DVec3::X, -DVec3::Y, DVec3::new(0.3, -0.2, 1.0)] {
        let grid = Grid::new(&ledge(), up, 0.4).unwrap();
        let [part, support] = grid.volumes();
        assert!((part / whole - 1.0).abs() < 0.02, "{up}: {part}");
        assert_eq!(support, 0.0);
        assert_eq!(grid.loose(), 1);
    }
}

#[test]
fn what_hangs_is_held_down_to_the_plate() {
    let mut grid = Grid::new(&ledge(), DVec3::Z, 0.5).unwrap();
    assert!((grid.plate - 5.0).abs() < 1e-12, "the plate is under it");
    grid.hold_up(45f64.to_radians(), 0.25);
    let [_, support] = grid.volumes();
    // All of the room below but the column beside the foot, which carries
    // itself.
    let room = 0.25 * 7.5 * 4.0 * 5.0;
    assert!((support / room - 1.0).abs() < 1e-3, "{support} for {room}");
    grid.hold_up(0.0, 0.25);
    assert_eq!(grid.volumes()[1], 0.0);
}

#[test]
fn a_place_of_the_part_is_found_again() {
    let up = DVec3::new(0.0, -1.0, 0.0);
    let grid = Grid::new(&ledge(), up, 0.5).unwrap();
    let p = DVec3::new(3.0, 4.0, 11.0);
    let q = grid.there(p);
    assert!(q.z.abs() < 1e-12, "y = 4 lies on the plate now");
    let n = grid.frame.origin.z;
    assert_eq!(n, 0.0);
    // One cube wide steps along the way up are steps against y.
    assert!((grid.back(DVec3::Z) - up).length() < 1e-12);
    // A state that moves everything up by its height reads as such.
    let nodes = grid.frame.dims.map(|n| n + 1);
    let state = State {
        layers: grid.layers(),
        moved: (0..nodes[0] * nodes[1] * nodes[2])
            .map(|n| DVec3::Z * (n / (nodes[0] * nodes[1])) as f64 * grid.frame.cell)
            .collect(),
        stress: vec![[1.0, 2.0, 3.0, 0.0, 0.0, 0.0]; grid.part.len()],
        yielded: vec![0.0; grid.part.len()],
    };
    let read = crate::Reading::new(&grid, &state);
    let p = DVec3::new(3.0, 1.0, 11.0);
    assert!((read.moved(p) - up * 3.0).length() < 1e-6);
    // Up is y: its stress is the third one.
    assert!((read.stress(p)[1] - 3.0).abs() < 1e-6);
}

#[test]
fn what_makes_no_grid_is_refused() {
    assert_eq!(Grid::new(&[], DVec3::Z, 1.0), Err(PrintError::Empty));
    let much = Grid::new(&ledge(), DVec3::Z, 0.01);
    assert!(matches!(much, Err(PrintError::TooFine { .. })));
}
