// SPDX-License-Identifier: AGPL-3.0-or-later
//! Far fields of currents that are known: a short dipole, two of them, and
//! one over a wall of metal.

use super::*;
use std::f64::consts::PI;

const K: f64 = 0.02;

pub(super) fn dipole(at: V3, along: usize) -> Source {
    let mut electric = [NOTHING; 3];
    electric[along] = ONE;
    Source {
        at,
        electric,
        magnetic: [NOTHING; 3],
    }
}

pub(super) fn far(sources: Vec<Source>, mirrors: Vec<Mirror>) -> FarField {
    FarField {
        wave_number: K,
        sources,
        mirrors,
        centre: [0.0; 3],
        power: 1.0,
    }
}

/// `P = Z0 (k I l)² / 12π`, directivity 1.5, 90° between the half powers.
#[test]
fn a_short_dipole_sends_as_the_formula_says() {
    let f = far(vec![dipole([0.0; 3], 2)], Vec::new());
    let p = pattern(&f, 36);
    let wanted = Z0 * K * K / (12.0 * PI);
    assert!(
        (p.power / wanted - 1.0).abs() < 2e-3,
        "{}",
        p.power / wanted
    );
    assert!((p.over_even(wanted) - 1.5).abs() < 1e-9);
    assert!((p.peak[0] - 0.5 * PI).abs() < 1e-3);
    let beam = Beam::of(&f, &p);
    assert!((beam.width.unwrap() - 0.5 * PI).abs() < 1e-3);
    assert!((beam.back.unwrap() - 1.0).abs() < 1e-9);
    // Straight: no end to the ratio of the axes.
    assert!(f.axial_ratio(1.0, 0.3) > 1e3);
}

/// Upright over metal it is as if there were two: four times the intensity.
#[test]
fn a_wall_of_metal_mirrors_a_dipole() {
    let wall = Mirror {
        axis: 2,
        at: 0.0,
        side: 1.0,
        metal: true,
    };
    let own = dipole([0.0, 0.0, 1e-6], 2);
    let both = vec![own, own.mirrored(&wall, 0.0)];
    let f = far(both, vec![wall]);
    let alone = far(vec![own], Vec::new());
    let ray = directions(0.4 * PI, 0.2)[0];
    assert!((f.intensity(ray) / alone.intensity(ray) - 4.0).abs() < 1e-6);
    assert_eq!(f.intensity(directions(0.6 * PI, 0.0)[0]), 0.0);
    // Lying on the metal it is as good as gone.
    let flat = dipole([0.0, 0.0, 1e-6], 0);
    let f = far(vec![flat, flat.mirrored(&wall, 0.0)], vec![wall]);
    assert!(f.intensity([0.0, 0.0, 1.0]) < 1e-9 * alone.intensity(ray));
}

#[test]
fn two_dipoles_a_quarter_turn_apart_send_a_round_wave() {
    let mut other = dipole([0.0; 3], 1);
    other.electric = other.electric.map(|v| v * J);
    let f = far(vec![dipole([0.0; 3], 0), other], Vec::new());
    assert!((f.axial_ratio(0.0, 0.0) - 1.0).abs() < 1e-6);
    assert!(f.axial_ratio(0.5 * PI, 0.0) > 1e3);
}
