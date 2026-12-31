// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use kangal_field::generate::box_tet4;

#[test]
fn the_longest_edge_sets_the_highest_frequency() {
    let mesh = box_tet4(&[0.0, 0.3, 0.4], &[0.0, 0.1], &[0.0, 0.1]);
    let fine = Fineness::of(&mesh);
    assert!((fine.longest - (0.09f64 + 0.01 + 0.01).sqrt()).abs() < 1e-12);
    let highest = fine.highest(340.0);
    assert_eq!(fine.verdict(0.999 * highest, 340.0), Verdict::Good);
    assert_eq!(fine.verdict(1.001 * highest, 340.0), Verdict::Rough);
    assert_eq!(fine.verdict(2.0 * highest, 340.0), Verdict::TooCoarse);
    assert!((fine.size_for(highest, 340.0) - fine.longest).abs() < 1e-12);
    // Parabolic elements carry more.
    assert!(Fineness::of(&mesh.to_tet10()).highest(340.0) > 2.0 * highest);
}
