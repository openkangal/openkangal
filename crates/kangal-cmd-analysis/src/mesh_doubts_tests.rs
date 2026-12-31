// SPDX-License-Identifier: AGPL-3.0-or-later
//! When elements lie flat in a wall, and how its measures are told. The studies
//! themselves are in `kangal-commands/tests/analysis/session_thin_part_tests.rs`.

use super::*;

#[test]
fn elements_lie_flat_when_they_are_longer_than_the_wall_is_thick() {
    let mut spec = MeshSpec::of_size(5.0);
    assert!(lies_flat(1.0, 5.0, &spec));
    assert!(!lies_flat(4.0, 5.0, &spec));
    spec.detail.across = Some(2);
    assert!(!lies_flat(1.0, 5.0, &spec));
}

#[test]
fn measures_are_told_with_two_digits() {
    assert!((two_digits(0.9434) - 0.94).abs() < 1e-12);
    assert!((two_digits(12.61) - 13.0).abs() < 1e-12);
}
