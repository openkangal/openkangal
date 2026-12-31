// SPDX-License-Identifier: AGPL-3.0-or-later
//! The hand formulas against tabled and limiting values.

use super::*;

fn close(got: f64, want: f64, part: f64) {
    assert!(
        (got - want).abs() <= part * want.abs(),
        "{got} is not {want}"
    );
}

/// The table of the elastica: `F L² / E I` of 1, 2, 5 and 10 move the end by
/// these parts of the length.
#[test]
fn the_elastica_meets_its_table() {
    for (alpha, along, across) in [
        (1.0, 0.05643, 0.30172),
        (2.0, 0.16064, 0.49346),
        (5.0, 0.38763, 0.71379),
        (10.0, 0.55500, 0.81061),
    ] {
        let [u, w] = large_deflection(1.0, 1.0, alpha);
        close(u, along, 1e-4);
        close(w, across, 1e-4);
    }
    // A small force: F L³ / 3 E I.
    close(large_deflection(100.0, 5e4, 1e-3)[1], 1e3 / 1.5e5, 1e-6);
}

#[test]
fn limits_fit_together() {
    let (a, b, s) = (100.0, 200.0, 240.0);
    // First yield after von Mises with the volume kept: s/√3 (1 - a²/b²).
    close(tube_pressure(a, b, a, s), s / 3f64.sqrt() * 0.75, 1e-12);
    close(tube_limit_pressure(a, b, s), 192.0906, 1e-6);
    close(
        plastic_moment(2.0, 3.0, s) / yield_moment(2.0, 3.0, s),
        1.5,
        1e-12,
    );
    // Small stretch: Young's modulus of rubber is 3 times its shear modulus.
    close(rubber_pull(0.3, 0.1, 1.0 + 1e-6) / 1e-6, 6.0 * 0.4, 1e-5);
}
