// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `delaunay`.

use super::*;

#[test]
fn random_points_give_a_delaunay_triangulation() {
    let mut seed = 7u64;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let pts: Vec<DVec3> = (0..300).map(|_| DVec3::new(rnd(), rnd(), rnd())).collect();
    let mut d = Delaunay::new(DVec3::ZERO, DVec3::ONE);
    for i in morton_order(&pts) {
        d.insert(pts[i], NONE).unwrap();
    }
    d.validate(true);
    // Volume of the triangulation equals the enclosing box.
    let vol: f64 = d
        .tets
        .iter()
        .filter(|t| t.alive)
        .map(|t| {
            let p = t.v.map(|v| d.pts[v as usize]);
            crate::predicates::volume6(p[0], p[1], p[2], p[3]) / 6.0
        })
        .sum();
    let side = 8.0f64 * 1.0;
    assert!((vol - side.powi(3)).abs() < 1e-6 * side.powi(3));
}

#[test]
fn a_cubic_grid_is_degenerate_but_valid() {
    let mut pts = Vec::new();
    for i in 0..5 {
        for j in 0..5 {
            for k in 0..5 {
                pts.push(DVec3::new(i as f64, j as f64, k as f64));
            }
        }
    }
    let mut d = Delaunay::new(DVec3::ZERO, DVec3::splat(4.0));
    for i in morton_order(&pts) {
        d.insert(pts[i], NONE).unwrap();
    }
    d.validate(false);
    assert_eq!(
        d.insert(DVec3::new(1.0, 2.0, 3.0), NONE).unwrap_err(),
        InsertError::Duplicate(
            (8 + morton_order(&pts)
                .iter()
                .position(|&i| pts[i] == DVec3::new(1.0, 2.0, 3.0))
                .unwrap()) as u32
        )
    );
}

#[test]
fn a_point_is_found_without_the_walk() {
    let mut d = Delaunay::new(DVec3::ZERO, DVec3::ONE);
    for i in 0..40 {
        let t = i as f64;
        let p = DVec3::new((t * 0.37).fract(), (t * 0.71).fract(), (t * 0.13).fract());
        d.insert(p, NONE).unwrap();
    }
    for p in [DVec3::splat(0.4), DVec3::new(0.9, 0.1, 0.55)] {
        let (walked, looked) = (d.locate(p, NONE).unwrap(), d.holding(p).unwrap());
        assert_eq!(walked, looked);
    }
    assert_eq!(d.holding(DVec3::splat(100.0)), None);
    assert_eq!(
        d.locate(DVec3::splat(f64::NAN), NONE),
        Err(InsertError::Outside)
    );
}

/// Two tets on the same four corners with two faces in common, as a sliver taken off
/// the skin and one that comes to lie on it: each face leads back to itself. Took one
/// for the other, the links broke at the next flip, and the tets around a vertex were
/// all those of the mesh.
#[test]
fn two_faces_in_common_are_told_apart() {
    let mut d = Delaunay::new(DVec3::ZERO, DVec3::ONE);
    let first = d.tets.len() as u32;
    let tet = |v: [u32; 4], n: [u32; 4]| Tet {
        v,
        n,
        alive: true,
        inside: true,
        stamp: 0,
    };
    d.tets
        .push(tet([0, 1, 2, 3], [NONE, NONE, first + 1, first + 1]));
    d.tets.push(tet([3, 2, 0, 1], [first, first, NONE, NONE]));
    assert_eq!(d.back(first, 2), Some(1));
    assert_eq!(d.back(first, 3), Some(0));
    assert_eq!(d.back(first + 1, 0), Some(3));
    assert_eq!(d.back(first, 0), None);
}
