// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::blur::Cone;
use crate::distance::signed_distance;
use crate::parts::parts;
use crate::*;
use glam::DVec3;

fn frame(size: f64, cell: f64) -> Frame {
    Frame::around(DVec3::splat(-size), DVec3::splat(size), cell, 0).unwrap()
}

/// A ring, whose distance is known everywhere.
fn ring(p: DVec3) -> f64 {
    let around = (p.x * p.x + p.y * p.y).sqrt() - 12.0;
    (around * around + p.z * p.z).sqrt() - 5.0
}

#[test]
fn a_box_is_centred_in_its_grid() {
    let f = Frame::around(DVec3::ZERO, DVec3::new(10.0, 4.1, 3.0), 1.0, 2).unwrap();
    assert_eq!(f.dims, [14, 9, 7]);
    let (lo, hi) = f.bounds();
    assert!(((lo + hi) * 0.5 - DVec3::new(5.0, 2.05, 1.5)).length() < 1e-12);
    assert_eq!(f.cube(f.index([3, 8, 5])), [3, 8, 5]);
    assert_eq!(f.cube_at(f.centre([3, 8, 5])), Some([3, 8, 5]));
    assert_eq!(
        Frame::around(DVec3::ZERO, DVec3::ONE, 0.0, 0),
        Err(FrameError::Cell)
    );
}

/// The product of the counts must not run over into a small number.
#[test]
fn a_grid_past_all_numbers_is_refused() {
    let half = 1usize << (usize::BITS / 2);
    let mut f = frame(5.0, 1.0);
    f.dims = [half, half, 1];
    assert_eq!(f.len(), usize::MAX);
    assert!(!f.is_empty());
    assert!(matches!(f.check_dense(), Err(FrameError::TooMany { .. })));
    f.dims = [half, half, 0];
    assert!(f.is_empty() && f.len() == 0);
}

#[test]
fn both_rules_are_true_to_linear_fields_and_give_their_slope() {
    let f = |p: DVec3| 2.0 * p.x - p.y + 0.5 * p.z + 3.0;
    let grid = Dense::of(frame(5.0, 1.0), |p| f(p) as f32).unwrap();
    for rule in [Smoothness::Linear, Smoothness::Cubic] {
        // Away from the sides, where the last value is held.
        for p in [DVec3::new(0.2, -1.7, 2.1), DVec3::new(-2.4, 2.9, 0.0)] {
            let (v, g) = Smooth::new(&grid, rule).value_gradient(p);
            assert!((v - f(p)).abs() < 1e-5, "{v}");
            assert!((g - DVec3::new(2.0, -1.0, 0.5)).length() < 1e-5, "{g}");
        }
    }
}

#[test]
fn the_range_of_a_box_holds_what_is_read_in_it() {
    let grid = Dense::of(frame(20.0, 1.0), |p| ring(p) as f32).unwrap();
    let range = Range::of(&grid);
    let smooth = Smooth::new(&grid, Smoothness::Cubic);
    for (c, half) in [
        (DVec3::new(11.0, 3.0, 1.0), 0.7),
        (DVec3::ZERO, 9.0),
        (DVec3::splat(18.0), 5.0),
    ] {
        let (lo, hi) = (c - DVec3::splat(half), c + DVec3::splat(half));
        let (a, b) = smooth.reach(lo, hi);
        let [least, most] = range.over(a, b).map(f64::from);
        for n in 0..343 {
            let t = DVec3::new((n % 7) as f64, (n / 7 % 7) as f64, (n / 49) as f64) / 6.0;
            let v = smooth.value(lo + (hi - lo) * t);
            assert!(
                v >= least - 1e-6 && v <= most + 1e-6,
                "{v} not in {least}..{most}"
            );
        }
    }
}

/// A field that is no distance: its steepness varies fifty-fold.
#[test]
fn the_distance_to_a_level_is_that_of_the_ring() {
    let steep = |p: DVec3| (-ring(p) * (1.0 + 0.02 * (p.x + 20.0)) * 0.3).tanh() as f32;
    let grid = Dense::of(frame(20.0, 0.5), steep).unwrap();
    let d = signed_distance(&grid, 0.0, Smoothness::Cubic).unwrap();
    let worst = |from: f64, to: f64| {
        (0..d.values().len())
            .map(|n| {
                let p = d.frame().centre(d.frame().cube(n));
                (ring(p), f64::from(d.values()[n]))
            })
            .filter(|(want, _)| (from..to).contains(&want.abs()))
            .map(|(want, got)| (want - got).abs())
            .fold(0.0, f64::max)
    };
    // A tenth of a voxel near the surface, a little more on the ring's axis,
    // where the surface is as near on all sides.
    let (near, far) = (worst(0.0, 4.0), worst(4.0, 50.0));
    println!("off by {near} near the surface, {far} far from it");
    assert!(near < 0.05, "{near}");
    assert!(far < 0.1, "{far}");
    let all_out = Dense::filled(frame(2.0, 0.5), 0f32).unwrap();
    assert!(signed_distance(&all_out, 0.5, Smoothness::Cubic).is_none());
}

#[test]
fn a_sparse_grid_keeps_the_band_and_comes_back_from_its_bytes() {
    let f = frame(20.0, 0.25);
    let grid = Sparse::of(f, 1.0, ring, &|| false).unwrap();
    let (own, all) = grid.bricks();
    assert!(4 * own < all, "{own} of {all}");
    for at in [
        [128, 80, 80],
        [80, 80, 80],
        [0, 0, 0],
        [148, 80, 81],
        [151, 80, 80],
    ] {
        let want = ring(f.centre(at)).clamp(-1.0, 1.0);
        assert!((f64::from(grid.value(at)) - want).abs() < 1e-6, "{at:?}");
    }
    let bytes = grid.to_bytes();
    assert!(bytes.len() < 4 * grid.memory() / 6);
    let back = Sparse::from_bytes(&bytes).unwrap();
    assert_eq!(back.bricks, grid.bricks);
    let off = back
        .values
        .iter()
        .zip(&grid.values)
        .map(|(a, b)| (a - b).abs());
    assert!(off.fold(0.0, f32::max) < 2e-5);
    // Written again it is the same file.
    assert_eq!(back.to_bytes(), bytes);

    assert_eq!(Sparse::from_bytes(b"PNG "), Err(StoredError::NotAGrid));
    for cut in [5, 30, 60, bytes.len() - 1] {
        assert_eq!(Sparse::from_bytes(&bytes[..cut]), Err(StoredError::Damaged));
    }
    assert_eq!(
        Sparse::of(f, 1.0, ring, &|| true),
        Err(SparseError::Stopped)
    );
    assert_eq!(Sparse::of(f, 0.3, ring, &|| false), Err(SparseError::Band));
}

#[test]
fn a_dense_grid_gives_the_same_bricks() {
    let f = frame(16.0, 0.5);
    let dense = Dense::of(f, |p| ring(p) as f32).unwrap();
    let a = Sparse::of(f, 1.5, ring, &|| false).unwrap();
    let b = Sparse::of_dense(&dense, 1.5).unwrap();
    assert_eq!(a, b);
}

#[test]
fn two_balls_are_two_parts() {
    let balls =
        |p: DVec3| p.distance(DVec3::splat(4.0)) < 3.0 || p.distance(DVec3::splat(-4.0)) < 2.0;
    let found = parts(&Dense::of(frame(8.0, 0.5), balls).unwrap(), |v| v);
    assert_eq!(found.sizes.len(), 2);
    assert_eq!(found.largest(), Some(2));
    assert_eq!(found.of.iter().filter(|n| **n == 1).count(), found.sizes[0]);
}

#[test]
fn a_cone_sums_its_neighbours_and_is_symmetric() {
    let dims = [6, 5, 4];
    let cone = Cone::new(dims, 1.5);
    let mut one = vec![0f32; 120];
    let at = 2 + 6 * (2 + 5);
    one[at] = 1.0;
    let sums = cone.sum(&one);
    assert!((sums[at] - 1.5).abs() < 1e-6 && (sums[at + 1] - 0.5).abs() < 1e-6);
    assert!((sums[at + 7] - (1.5 - 2f32.sqrt())).abs() < 1e-6);
    let (a, b): (Vec<f32>, Vec<f32>) = (0..120)
        .map(|n| ((n * 7 % 11) as f32, (n * 5 % 13) as f32))
        .unzip();
    let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| f64::from(a * b)).sum::<f64>();
    let (left, right) = (dot(&cone.sum(&a), &b), dot(&a, &cone.sum(&b)));
    assert!((left / right - 1.0).abs() < 1e-6);
}
