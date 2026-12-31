// SPDX-License-Identifier: AGPL-3.0-or-later
//! Air and other gases against the numbers of the laws worked out apart, and
//! a wire in a tube, whose field is known.

use super::*;

const AIR_1: Filling = Filling {
    gas: Gas::Air,
    pressure: 1.0,
    temperature: WARM,
};

#[track_caller]
fn near(v: f64, wanted: f64, part: f64) {
    assert!((v - wanted).abs() < part * wanted, "{v} is not {wanted}");
}

#[test]
fn electrons_grow_in_air() {
    for (e, a) in [
        (30.0, 13.083),
        (50.0, 114.977),
        (100.0, 890.321),
        (200.0, 2961.704),
    ] {
        near(CM * AIR_1.grows(KV_CM * e), a, 1e-4);
    }
    let [least, _] = AIR_1.holds();
    assert!(AIR_1.grows(0.999 * least) < 0.0 && AIR_1.grows(1.001 * least) > 0.0);
    // Warm air is thin air.
    let warm = Filling {
        pressure: 2.0,
        temperature: 2.0 * WARM,
        ..AIR_1
    };
    near(warm.grows(5e3), AIR_1.grows(5e3), 1e-12);
}

#[test]
fn even_gaps_in_air() {
    for (long, volts, needs) in [
        (0.1, 882.344, 6.572_507),
        (1.0, 4_388.125, 7.198_527),
        (5.0, 16_169.59, 10.152_462),
        (10.0, 30_287.75, 13.933_371),
        (50.0, 133_680.88, 20.009_438),
    ] {
        near(even_gap(long, &AIR_1).unwrap(), volts, 1e-5);
        near(AIR_1.needs(long), needs, 1e-6);
    }
    // So thin that the metal itself gives electrons.
    assert_eq!(even_gap(1e-3, &AIR_1), None);
}

#[test]
fn a_wire_in_a_tube_starts_at_the_wire() {
    for (r, volts, field, reach, needs) in [
        (0.5, 16_573.1, 7_197.6, 0.928_1, 7.147_54),
        (5.0, 50_747.5, 4_407.87, 3.745_9, 9.212_85),
    ] {
        // 1 V between them; close steps where the field is steep.
        let wide = (50.0f64 / r).ln();
        let line: Vec<[f64; 2]> = (0..=2000)
            .map(|i| {
                let at = r * (wide * f64::from(i) / 2000.0).exp();
                [at - r, 1.0 / (at * wide)]
            })
            .collect();
        let s = along(&line, &AIR_1).unwrap();
        near(s.times, volts, 1e-4);
        near(s.times * line[0][1], field, 1e-4);
        near(s.reach, reach, 1e-3);
        near(s.growth, needs, 1e-3);
    }
}

#[test]
fn even_gaps_by_two_constants() {
    let (a, b, back) = (112.5, 2737.5, 0.01);
    near(paschen(a, b, back, 1.0).unwrap(), 857.2, 1e-4);
    near(paschen(a, b, back, 100.0).unwrap(), 35_101.6, 1e-4);
    let [least, at] = paschen_least(a, b, back);
    near(least, 305.266, 1e-5);
    near(at, 0.111_512_9, 1e-5);
    assert_eq!(paschen(a, b, back, 0.03), None);
    // The same by the way along a line: 1 cm at 1 kPa.
    let gas = Filling {
        gas: Gas::Typed { a, b, back },
        pressure: 0.01,
        temperature: WARM,
    };
    near(even_gap(10.0, &gas).unwrap(), 857.2, 1e-4);
}
