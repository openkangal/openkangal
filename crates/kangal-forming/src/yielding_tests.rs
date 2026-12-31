// SPDX-License-Identifier: AGPL-3.0-or-later
//! Yield laws against the tests they are made from, and hardening.

use crate::shapes::{aluminium, near, plain};
use crate::{Directions, YieldLaw};
use kangal_sheet::{answer, Memory};

/// AA5754-O, arXiv 1703.10126.
const SHEET: Directions = Directions {
    strength: [1.0; 3],
    r: [0.663, 0.860, 0.717],
    both: [1.0, 0.9],
};

/// Strain across over strain through the thickness, pulled at `angle`.
fn pulled(law: &YieldLaw, angle: f64) -> [f64; 2] {
    let (sin, cos) = angle.to_radians().sin_cos();
    let (size, flow) = law.even_stress(&[cos * cos, sin * sin, sin * cos]);
    let across = flow[0] * sin * sin + flow[1] * cos * cos - flow[2] * sin * cos;
    [size, -across / (flow[0] + flow[1])]
}

#[test]
fn both_laws_give_the_r_values_back() {
    let hill = YieldLaw::hill(&SHEET).unwrap();
    let barlat = YieldLaw::barlat(&SHEET, 8.0).unwrap();
    for (angle, r) in [0.0, 45.0, 90.0].into_iter().zip(SHEET.r) {
        near(pulled(&hill, angle)[1], r, 1e-12);
        near(pulled(&barlat, angle)[1], r, 1e-7);
        near(pulled(&barlat, angle)[0], 1.0, 1e-7);
    }
    let (size, flow) = barlat.even_stress(&[1.0, 1.0, 0.0]);
    near(size, 1.0, 1e-7);
    near(flow[1] / flow[0], 0.9, 1e-7);
}

/// With all constants 1 the law is that of Hershey, and the slopes are those
/// of the value.
#[test]
fn an_even_sheet_yields_after_hershey() {
    let law = YieldLaw::barlat(&Directions::default(), 8.0).unwrap();
    let s = [1.0, 0.3, 0.2];
    // Principal stresses.
    let r = (0.35f64 * 0.35 + 0.04).sqrt();
    let (a, b) = (0.65 + r, 0.65 - r);
    let want = (0.5 * ((a - b).powi(8) + a.powi(8) + b.powi(8))).powf(0.125);
    let (size, flow) = law.even_stress(&s);
    near(size, want, 1e-9);
    for k in 0..3 {
        let moved = |by: f64| {
            let mut s = s;
            s[k] += by;
            law.even_stress(&s).0
        };
        near(flow[k], (moved(1e-6) - moved(-1e-6)) / 2e-6, 1e-6);
    }
    assert!(YieldLaw::barlat(
        &Directions {
            r: [0.0; 3],
            ..SHEET
        },
        8.0
    )
    .is_err());
}

/// Pulled far along the rolling direction the stress is that of the curve.
#[test]
fn a_pulled_point_follows_the_curve() {
    let metal = aluminium(YieldLaw::hill(&SHEET).unwrap());
    let mut memory = Memory::default();
    let r = 0.663;
    let mut last = None;
    for k in 1..=200 {
        let e = 0.2 * f64::from(k) / 200.0;
        // The width that leaves no stress across, nearly.
        let elastic = metal.stress(e).0 / metal.young;
        let across = -(e - elastic) * r / (1.0 + r) - 0.33 * elastic;
        let c = [(2.0 * e).exp(), (2.0 * across).exp(), 0.0];
        last = answer(&metal, c, &mut memory);
    }
    let last = last.unwrap();
    near(last.stress[0], metal.stress(memory.plastic).0, 0.01);
    assert!(
        last.stress[1].abs() < 0.03 * last.stress[0],
        "{:?}",
        last.stress
    );
    near(memory.plastic, 0.2 - last.stress[0] / metal.young, 0.01);
    near(last.through, -0.2 / (1.0 + r), 0.02);
}

/// Swift's law necks at `n - e0`, a plain one at once.
#[test]
fn necking_is_where_the_slope_meets_the_stress() {
    let mut metal = plain(100.0);
    assert_eq!(metal.necking(), 0.0);
    let at = |k: i32| 0.005 * f64::from(k);
    metal.curve = (0..=100)
        .map(|k| [at(k), 500.0 * (0.01 + at(k)).powf(0.2)])
        .collect();
    near(metal.necking(), 0.19, 0.03);
}
