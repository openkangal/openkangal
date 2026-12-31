// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values of the tables of NACA Report 1135 for a ratio of 1.4.

use super::*;

fn near(found: f64, table: f64) {
    assert!((found / table - 1.0).abs() < 1e-3, "{found} {table}");
}

#[test]
fn streams_without_loss() {
    near(rest_pressure(1.4, 2.0), 7.824);
    near(rest_temperature(1.4, 2.0), 1.8);
    near(area(1.4, 2.0), 1.6875);
    near(mach_of_area(1.4, 1.6875, true).unwrap(), 2.0);
    near(area(1.4, mach_of_area(1.4, 3.0, false).unwrap()), 3.0);
    assert_eq!(mach_of_area(1.4, 0.9, true), None);
    // Air at 1 bar and 288.15 K: 0.6847 / sqrt(R T) of the pressure.
    near(
        choked_flow(1.4, 287.05, 1e5, 288.15),
        0.6847e5 / 82715.5f64.sqrt(),
    );
}

#[test]
fn shocks() {
    let s = shock(1.4, 2.0).unwrap();
    near(s.mach, 0.57735);
    near(s.pressure, 4.5);
    near(s.density, 2.6667);
    near(s.rest_pressure, 0.72087);
    assert_eq!(shock(1.4, 0.9), None);
    // An edge of 10 degrees in a stream of twice the speed of sound.
    let angle = shock_angle(1.4, 2.0, 10f64.to_radians()).unwrap();
    near(angle.to_degrees(), 39.314);
    assert_eq!(shock_angle(1.4, 2.0, 30f64.to_radians()), None);
}
