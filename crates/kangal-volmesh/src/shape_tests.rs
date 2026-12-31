// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `shape`.

use super::*;
use crate::predicates::dihedral_range;

fn worst_angle(p: [DVec3; 4]) -> f64 {
    let (lo, hi) = dihedral_range(p);
    lo.min(180.0 - hi)
}

#[test]
fn the_regular_tet_has_the_shape_of_its_angle() {
    // cos of its dihedral angle is 1/3: shape 1 - 1/9.
    let p = [
        DVec3::new(1.0, 1.0, 1.0),
        DVec3::new(-1.0, 1.0, -1.0),
        DVec3::new(1.0, -1.0, -1.0),
        DVec3::new(-1.0, -1.0, 1.0),
    ];
    let q = shape(p);
    assert!((q - 8.0 / 9.0).abs() < 1e-14, "{q}");
    // Turned over it is no tet at all.
    assert_eq!(shape([p[1], p[0], p[2], p[3]]), -1.0);
}

#[test]
fn the_shape_is_the_sine_of_the_worst_dihedral_angle() {
    let mut seed = 11u64;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut seen = 0;
    for _ in 0..500 {
        let p = [(); 4].map(|_| DVec3::new(rnd(), rnd(), rnd()));
        let q = shape(p);
        if q < 0.0 {
            continue;
        }
        seen += 1;
        let want = level(worst_angle(p));
        assert!((q - want).abs() < 1e-9, "{q} {want}");
    }
    assert!(seen > 100);
}

#[test]
fn a_flat_tet_is_the_worst_shape() {
    let p = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::new(1.0, 1.0, 1e-9)];
    assert!(shape(p) >= 0.0 && shape(p) < 1e-15);
    let q = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::new(1.0, 1.0, 0.0)];
    assert_eq!(shape(q), -1.0);
}
