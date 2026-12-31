// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

#[test]
fn air_and_water_have_their_known_values() {
    let air = Medium::air(20.0, ATMOSPHERE);
    assert!((air.speed - 343.2).abs() < 0.1, "{}", air.speed);
    assert!((air.density - 1.204).abs() < 0.001, "{}", air.density);
    let water = Medium::water(20.0);
    assert!((water.speed - 1482.4).abs() < 0.1, "{}", water.speed);
    assert!((water.density - 998.2).abs() < 0.05, "{}", water.density);
    assert!((Medium::water(4.0).density - 999.97).abs() < 0.02);
}

/// F. E. Jones and G. L. Harris, J. Res. Natl. Inst. Stand. Technol. 97 (1992)
/// 335, equation 3: Kell's densities on the temperature scale of 1990.
#[test]
fn the_density_of_water_agrees_with_a_second_formula() {
    for t in [5.0, 10.0, 20.0, 30.0, 40.0f64] {
        let known = 999.85308 + 6.32693e-2 * t - 8.523829e-3 * t.powi(2) + 6.943248e-5 * t.powi(3)
            - 3.821216e-7 * t.powi(4);
        let found = Medium::water(t).density;
        assert!((found - known).abs() < 0.006, "{t}: {found} {known}");
    }
}

#[test]
fn a_pressure_in_mpa_goes_with_mm() {
    let air = Medium::air(20.0, ATMOSPHERE);
    // 1 m/s is 1000 mm/s, and 1 Pa is 1e-6 MPa.
    let (si, mm) = (air.impedance(), air.in_mm().impedance() * 1000.0 * 1e6);
    assert!((si - mm).abs() < 1e-9 * si);
}

#[test]
fn values_that_are_none_are_refused() {
    for bad in [
        Medium::new(0.0, 1.0),
        Medium::new(1.0, f64::NAN),
        Medium {
            loss: -0.1,
            ..Medium::new(1.0, 1.0)
        },
    ] {
        assert!(bad.check().is_err());
    }
}
