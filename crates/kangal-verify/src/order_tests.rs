// SPDX-License-Identifier: AGPL-3.0-or-later
//! Orders read from made-up errors that follow a known power.

use super::*;

/// `c h^p` with `h = elements^(-1/3)`.
fn law(elements: usize, c: f64, p: f64) -> (usize, f64) {
    (elements, c * (elements as f64).powf(-p / 3.0))
}

#[test]
fn a_known_power_is_found_from_errors() {
    // Eight times the elements halve the size: the error falls to a quarter
    // for order 2.
    let p = from_errors(&[(1000, 0.04), (8000, 0.01)]).unwrap();
    assert!((p.value() - 2.0).abs() < 1e-12, "{p:?}");
    assert!(matches!(p, Observed::Reference(_)));
    // Only the two finest count.
    let runs = [law(100, 9.0, 1.0), law(700, 1.0, 3.0), law(5000, 1.0, 3.0)];
    assert!((from_errors(&runs).unwrap().value() - 3.0).abs() < 1e-9);
}

#[test]
fn a_known_power_is_found_from_values_with_an_unknown_limit() {
    for power in [1.0, 2.0, 3.7] {
        let runs = [500, 2100, 9000].map(|n| {
            let (n, e) = law(n, -0.8, power);
            (n, 3.1488 + e)
        });
        let p = from_values(&runs).unwrap();
        assert!((p.value() - power).abs() < 1e-6, "{power} {p:?}");
    }
}

#[test]
fn no_order_is_claimed_without_grounds() {
    assert_eq!(from_errors(&[(100, 0.1)]), None);
    assert_eq!(from_errors(&[(100, 0.1), (100, 0.05)]), None);
    assert_eq!(from_errors(&[(100, 1e-13), (800, 1e-14)]), None);
    assert_eq!(from_errors(&[(100, 0.1), (800, f64::NAN)]), None);
    assert_eq!(from_values(&[(100, 1.0), (800, 1.1)]), None);
    // To and fro.
    assert_eq!(from_values(&[(100, 1.0), (800, 1.1), (6400, 1.05)]), None);
    // Differences that grow.
    assert_eq!(from_values(&[(100, 1.0), (800, 1.1), (6400, 1.4)]), None);
}
