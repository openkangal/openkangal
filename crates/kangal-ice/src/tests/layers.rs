// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::*;

/// A body of -10 °C, 0.03 kg/(m² s) of water, 6000 W/m² to the air.
#[test]
fn the_first_ice_on_a_cold_body_freezes_whole() {
    let body = Cold { at: -10.0 };
    let (thick, shows) = body.grown(0.03, 6000.0, 600.0);
    assert!((shows.unwrap() - 5.447_276_4e-3).abs() < 1e-9, "{shows:?}");
    assert!((thick - 16.923_338_5e-3).abs() < 1e-8, "{thick}");
    // Before water shows all of it is ice.
    let (thick, shows) = body.grown(0.03, 6000.0, 100.0);
    assert_eq!((thick, shows), (0.03 * 100.0 / CLEAR, None));
    // So much is lost to the air that it is never wet.
    assert_eq!(body.grown(0.03, 11_000.0, 600.0).1, None);
    // Without a loss: the square of the thickness grows evenly.
    let (still, first) = body.grown(0.03, 0.0, 600.0);
    let first = first.unwrap();
    let a = 2.18 * 10.0 / (CLEAR * MELTS);
    let by_hand = (first * first + 2.0 * a * (600.0 - CLEAR * first / 0.03)).sqrt();
    assert!((still / by_hand - 1.0).abs() < 1e-9, "{still} {by_hand}");
    // Warm air holds it below where both pass the same heat.
    let (held, _) = body.grown(0.03, -2000.0, 1e6);
    assert!((held - 2.18 * 10.0 / 2000.0).abs() < 1e-6, "{held}");
}

#[test]
fn a_layer_on_a_round_wall_keeps_its_mass() {
    let mm = 1e-3;
    let rod = thick(5.0 * mm, [1.0 / (25.0 * mm), 0.0]);
    assert!((rod - 4.580_399e-3).abs() < 1e-8, "{rod}");
    assert!((thick(5.0 * mm, [0.0; 2]) - 5.0 * mm).abs() < 1e-15);
    // Of a ball of 25 mm: (R + B)³ - R³ = 3 R² s.
    let ball = thick(5.0 * mm, [40.0; 2]);
    let wanted = (25f64.powi(3) + 3.0 * 625.0 * 5.0).cbrt() - 25.0;
    assert!((ball / mm - wanted).abs() < 1e-6, "{ball}");
    // A bore of 10 mm is full once a half of its radius lies on it as a sheet.
    assert_eq!(thick(6.0 * mm, [-100.0, 0.0]), 10.0 * mm);
}
