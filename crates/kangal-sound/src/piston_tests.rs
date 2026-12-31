// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

/// `J1(1) = 0.440 050 585 744 9` and `J1(5) = -0.327 579 137 591 5`
/// (M. Abramowitz and I. A. Stegun, table 9.1).
#[test]
fn bessels_function_has_its_table_values() {
    assert!((bessel_over(1.0) - 0.440_050_585_744_9).abs() < 1e-10);
    assert!((5.0 * bessel_over(5.0) + 0.327_579_137_591_5).abs() < 1e-10);
    assert!((bessel_over(0.0) - 0.5).abs() < 1e-12);
}

/// Long waves: `(ka)²/2 + j 8 ka/(3 pi)` with a wall and `(ka)²/4 +
/// j 0.6133 ka` without; short ones meet the medium itself.
#[test]
fn a_mouth_has_its_known_limits() {
    let ka = 0.01;
    let with = flanged(ka);
    assert!((with.re / (0.5 * ka * ka) - 1.0).abs() < 1e-3);
    assert!((with.im / (8.0 * ka / (3.0 * PI)) - 1.0).abs() < 1e-3);
    let without = unflanged(ka);
    assert!((without.re / (0.25 * ka * ka) - 1.0).abs() < 1e-3);
    assert!((without.im / (0.6133 * ka) - 1.0).abs() < 1e-3);
    assert!((flanged(60.0) - c64::new(1.0, 0.0)).norm() < 0.02);
    assert!((unflanged(6.0) - c64::new(1.0, 0.0)).norm() < 0.02);
}
