// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks of a mode against values that are no numbers.

use super::*;

#[test]
fn what_is_no_number_is_no_mode() {
    assert!(square(0.5, 2.0, 0.0, 1.0).is_ok());
    for (theta, energy, unit) in [
        (f64::NAN, 2.0, 1.0),
        (0.5, f64::NAN, 1.0),
        (0.5, 2.0, f64::NAN),
        (0.5, 2.0, f64::INFINITY),
    ] {
        assert!(square(theta, energy, 0.0, unit).is_err());
    }
}

/// Nothing over nothing is not the whole mass.
#[test]
fn a_part_without_mass_takes_no_part() {
    assert_eq!(participation(&[3.0, 0.0, 4.0], 25.0), [0.36, 0.0, 0.64]);
    assert!(participation(&[0.0; 3], 0.0).iter().all(|p| p.is_nan()));
}
