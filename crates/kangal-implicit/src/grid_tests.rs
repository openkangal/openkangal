// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::{mesh, Graph, MeshSpec, Tape};
use std::sync::Arc;

fn ball(p: DVec3) -> f64 {
    p.length() - 8.0
}

fn frame(cell: f64) -> Frame {
    Frame::around(DVec3::splat(-10.0), DVec3::splat(10.0), cell, 0).unwrap()
}

/// A stored ball with an exact bore, meshed: its volume by the formula of
/// the ring that is left, `π h³ / 6` with `h` the bore's length.
#[test]
fn a_stored_ball_is_drilled_and_meshed() {
    let grid = Sparse::of(frame(0.25), 1.0, ball, &|| false).unwrap();
    let mut g = Graph::new();
    let stored = g.leaf(Arc::new(GridLeaf::distance("grid", grid)));
    let bore = g.cylinder(4.0, 40.0).unwrap();
    let root = g.difference(stored, bore).unwrap();
    let tape = Tape::new(&g, root).unwrap();
    let spec = MeshSpec::new(DVec3::splat(-9.0), DVec3::splat(9.0), 0.25);
    let (made, _) = mesh::mesh(&tape, &spec).unwrap();
    assert!(made.is_closed());
    let long = 2.0 * (64.0f64 - 16.0).sqrt();
    let want = std::f64::consts::PI * long.powi(3) / 6.0;
    assert!(
        (made.volume() / want - 1.0).abs() < 0.004,
        "{} for {want}",
        made.volume()
    );
}

#[test]
fn the_interval_holds_every_value() {
    let dense = Dense::of(frame(0.5), |p| ball(p) as f32).unwrap();
    let leaves = [
        GridLeaf::distance("a", Sparse::of(frame(0.5), 2.0, ball, &|| false).unwrap()),
        GridLeaf::whole_distance("b", dense.clone()),
        GridLeaf::field("c", dense),
    ];
    for leaf in &leaves {
        for n in 0..60 {
            let at = |s: usize| ((n * s) % 29) as f64 - 14.0;
            let lo = DVec3::new(at(7), at(11), at(13));
            let hi = lo + DVec3::splat(0.2 + (n % 6) as f64);
            let iv = leaf.interval(lo, hi);
            for m in 0..125 {
                let t = DVec3::new((m % 5) as f64, (m / 5 % 5) as f64, (m / 25) as f64) / 4.0;
                let v = leaf.eval(lo + (hi - lo) * t);
                assert!(iv.contains(v), "{} : {v} not in {iv:?}", leaf.name());
            }
        }
    }
    // Well inside it is not the distance to the grid's box.
    assert!(leaves.iter().all(|l| l.eval(DVec3::X) < -1.99));
    // Far from the grid the distance still grows, the field does not.
    assert!((leaves[0].eval(DVec3::X * 30.0) - 20.0).abs() < 1e-9);
    assert!(leaves[2].eval(DVec3::X * 30.0) < 2.0);
}

/// A mesh finer than the voxels asks for the cells the surface goes
/// through, not for all in the voxels it reads there.
#[test]
fn cells_much_finer_than_the_voxels_are_as_many_as_the_area_needs() {
    let grid = Sparse::of(frame(0.5), 2.0, ball, &|| false).unwrap();
    let mut g = Graph::new();
    let root = g.leaf(Arc::new(GridLeaf::distance("grid", grid)));
    let tape = Tape::new(&g, root).unwrap();
    let cell = 0.1;
    let at = crate::Grid::around(DVec3::splat(-9.0), DVec3::splat(9.0), cell).unwrap();
    let (cells, _) = crate::search::surface_cells(&tape, &at, &crate::Limits::default()).unwrap();
    let area = 4.0 * std::f64::consts::PI * 64.0 / (cell * cell);
    let share = cells.len() as f64 / area;
    assert!(
        (1.0..2.5).contains(&share),
        "{share} cells for each of the area"
    );
}
