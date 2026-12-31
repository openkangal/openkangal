// SPDX-License-Identifier: AGPL-3.0-or-later
//! The hand formulas against their limits and heat balances.

use super::*;

fn near(a: f64, b: f64, part: f64) {
    assert!((a - b).abs() <= part * b.abs().max(1e-12), "{a} is not {b}");
}

#[test]
fn a_thin_tube_is_a_wall() {
    let sides = [
        Side::Held(400.0),
        Side::Fluid {
            film: 0.05,
            around: 300.0,
        },
    ];
    let tube = Shell::Cylinder {
        inner: 1e5,
        outer: 1e5 + 8.0,
        length: 1.0,
    };
    let wall = Shell::Wall {
        thickness: 8.0,
        area: tube.areas()[1],
    };
    let (a, b) = (through(tube, 16.0, sides), through(wall, 16.0, sides));
    near(a.heat, b.heat, 1e-4);
    // What crosses the wall leaves through the film.
    near(
        0.05 * wall.areas()[1] * (b.surfaces[1] - 300.0),
        b.heat,
        1e-12,
    );
}

#[test]
fn a_short_fin_is_as_warm_as_its_root() {
    let fin_of = |length| Fin {
        length,
        section: 20.0,
        outline: 24.0,
        conductivity: 200.0,
        film: 0.05,
        root: 370.0,
        around: 290.0,
    };
    let short = fin(&fin_of(1e-3));
    near(short.tip, 370.0, 1e-6);
    near(short.efficiency, 1.0, 1e-6);
    let long = fin(&fin_of(2000.0));
    near(long.tip, 290.0, 1e-6);
    near(
        long.heat,
        (0.05f64 * 24.0 * 200.0 * 20.0).sqrt() * 80.0,
        1e-9,
    );
}

#[test]
fn the_error_function_has_its_known_values() {
    near(erfc(0.0), 1.0, 1e-15);
    near(erfc(0.5), 0.479_500_122_186_953_5, 1e-14);
    near(erfc(1.0), 0.157_299_207_050_285_13, 1e-14);
    near(erfc(3.0), 2.209_049_699_858_544e-5, 1e-13);
    // Both ways of working it out meet.
    near(erfc(2.5 - 1e-12), erfc(2.5), 1e-9);
}

#[test]
fn a_lumped_body_has_changed_by_63_percent_after_its_time_constant() {
    let b = LumpedBody {
        volume: 1000.0,
        surface: 600.0,
        capacity: 3.6e-3,
        conductivity: 200.0,
        film: 1e-4,
        start: 400.0,
        around: 300.0,
    };
    near(b.time_constant(), 60.0, 1e-12);
    near(b.at(60.0), 300.0 + 100.0 / 1f64.exp(), 1e-12);
    assert!(b.biot() < 1e-5);
}
