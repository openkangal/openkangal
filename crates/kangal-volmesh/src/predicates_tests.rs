// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `predicates`.

use super::*;

#[test]
fn signs_follow_the_field_convention() {
    let o = DVec3::ZERO;
    let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
    assert!(orient(o, x, y, z) > 0.0);
    assert!(orient(o, y, x, z) < 0.0);
    assert!(volume6(o, x, y, z) > 0.0);
    assert!(insphere(o, x, y, z, DVec3::splat(0.3)) > 0.0);
    assert!(insphere(o, x, y, z, DVec3::splat(2.0)) < 0.0);
    assert_eq!(insphere(o, x, y, z, DVec3::new(1.0, 1.0, 0.0)), 0.0);
    let cc = circumcenter(o, x, y, z);
    assert!((cc - DVec3::splat(0.5)).length() < 1e-15);
    let (tc, r) = tri_circle(o, 2.0 * x, 2.0 * y);
    assert!((tc - DVec3::new(1.0, 1.0, 0.0)).length() < 1e-15);
    assert!((r - 2f64.sqrt()).abs() < 1e-15);
}

#[test]
fn regular_tet_quality() {
    let p = [
        DVec3::new(1.0, 1.0, 1.0),
        DVec3::new(1.0, -1.0, -1.0),
        DVec3::new(-1.0, 1.0, -1.0),
        DVec3::new(-1.0, -1.0, 1.0),
    ];
    let p = if volume6(p[0], p[1], p[2], p[3]) < 0.0 {
        [p[1], p[0], p[2], p[3]]
    } else {
        p
    };
    let (lo, hi) = dihedral_range(p);
    assert!((lo - 70.528779).abs() < 1e-5 && (hi - 70.528779).abs() < 1e-5);
    assert!((radius_edge(p) - 6f64.sqrt() / 4.0).abs() < 1e-12);
}

#[test]
fn a_tet_without_size_is_the_worst_there_is() {
    assert_eq!(radius_edge([DVec3::X; 4]), f64::INFINITY);
}
