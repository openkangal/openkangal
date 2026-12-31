// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes and values no scanner gives, and work that is stopped.

use super::*;
use crate::smoothing::smooth;

fn never() -> bool {
    false
}

/// A box without its lid.
fn open_box() -> (Vec<DVec3>, Vec<[u32; 3]>) {
    let corner = |n: u32| DVec3::new((n & 1).into(), (n >> 1 & 1).into(), (n >> 2).into()) * 10.0;
    let sides: [[u32; 4]; 5] = [
        [0, 2, 3, 1],
        [0, 1, 5, 4],
        [1, 3, 7, 5],
        [3, 2, 6, 7],
        [2, 0, 4, 6],
    ];
    let triangles = sides
        .iter()
        .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]);
    ((0..8).map(corner).collect(), triangles.collect())
}

const OPTIONS: Options = Options {
    voxel: 0.5,
    band: 2.0,
    holes: 0.0,
    pieces: 0.02,
};

#[test]
fn long_thin_caps_are_not_cut_without_end() {
    // No area to speak of, but a thousand kilometres long.
    let thin = [
        DVec3::ZERO,
        DVec3::new(0.0, 1e-9, 0.0),
        DVec3::new(1e9, 0.0, 0.0),
    ];
    let caps = vec![thin; 4];
    let side = caps::side(&caps, 0.1, 1e5);
    let mut out = Vec::new();
    for t in caps {
        caps::cut(t, side, &mut out);
    }
    assert!((4..=100_000).contains(&out.len()), "{}", out.len());
    // What needs no larger side keeps the one asked for.
    let small = [DVec3::ZERO, DVec3::X, DVec3::Y];
    assert_eq!(caps::side(&[small], 0.1, 1e5), 0.1);
}

#[test]
fn places_beyond_all_numbers_are_refused() {
    let (mut p, t) = open_box();
    p[7] = DVec3::splat(1e308);
    p[0] = DVec3::splat(-1e308);
    assert!(grid_of(&p, &t, &OPTIONS, &never).is_err());
    let _ = usual_voxel(&p, &t).is_none_or(|v| v.is_finite());
    let tiny: Vec<DVec3> = open_box().0.iter().map(|p| *p * 1e-320).collect();
    assert_eq!(usual_voxel(&tiny, &t), None);
}

#[test]
fn a_share_over_all_keeps_the_largest_piece() {
    let (p, t) = open_box();
    let all = Options {
        pieces: 5.0,
        ..OPTIONS
    };
    let (_, report) = grid_of(&p, &t, &all, &never).unwrap();
    assert_eq!((report.pieces, report.holes), (0, 1));
}

#[test]
fn a_point_on_the_middle_of_a_patch_has_a_winding_number() {
    let t = [DVec3::ZERO, DVec3::X * 1e-120, DVec3::Y * 1e-120];
    let tree = Tree::new(vec![t; 16]);
    let near = DVec3::new(1e-110, 0.0, 1e-110);
    assert!(tree.winding(near).is_finite());
    assert!(tree.distance(near, 1.0).is_finite());
}

#[test]
fn stopped_work_says_so_and_no_number_smooths_nothing() {
    let (p, t) = open_box();
    let stopped = grid_of(&p, &t, &OPTIONS, &|| true);
    assert_eq!(stopped.err(), Some(ScanError::Grid(SparseError::Stopped)));
    let (grid, _) = grid_of(&p, &t, &OPTIONS, &never).unwrap();
    for (amount, stop) in [(f64::NAN, false), (1.0, true)] {
        let mut own = grid.clone();
        smooth(&mut own, amount, &move || stop);
        assert!(own == grid);
    }
}
