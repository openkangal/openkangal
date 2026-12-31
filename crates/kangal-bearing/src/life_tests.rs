// SPDX-License-Identifier: AGPL-3.0-or-later
//! The factors on the life.

use super::*;

const BALL: Kind = Kind::Balls {
    grooves: [0.52; 2],
    angle: 0.0,
};
const ROLLER: Kind = Kind::Rollers { length: 10.0 };

#[test]
fn the_reliability_is_read_from_the_table_and_between() {
    assert_eq!(for_reliability(0.9), 1.0);
    assert_eq!(for_reliability(0.95), 0.64);
    assert_eq!(for_reliability(0.99), 0.25);
    assert!((for_reliability(0.925) - 0.82).abs() < 1e-12);
}

/// The factor joins where its ranges meet, grows with the film and with the
/// room to the endless load, and stays within its limits.
#[test]
fn the_factor_for_oil_joins_and_grows() {
    for kind in [BALL, ROLLER] {
        for film in [0.4, 1.0] {
            let (below, above) = (for_oil(kind, film - 1e-9, 0.5), for_oil(kind, film, 0.5));
            assert!((below / above - 1.0).abs() < 0.02, "{below} {above}");
        }
        assert!(for_oil(kind, 2.0, 0.2) > for_oil(kind, 0.5, 0.2));
        assert!(for_oil(kind, 2.0, 0.5) > for_oil(kind, 2.0, 0.2));
        assert!((for_oil(kind, 0.01, 0.0) - 0.1).abs() < 1e-3);
        assert_eq!(for_oil(kind, 4.0, 5.0), 50.0);
        assert_eq!(for_oil(kind, 4.0, 1.0), for_oil(kind, 9.0, 1.0));
    }
}

/// The published equation for balls, written out for a film of 0.8 and a load
/// of ten times the endless one in clean oil. Its diagram shows 1.5 there.
#[test]
fn the_factor_of_balls_is_that_of_the_catalogue() {
    let oil: f64 = 2.56705 - 1.99866 / 0.8_f64.powf(0.190870);
    let by_hand = 0.1 * (1.0 - oil.powf(0.83) * 0.1_f64.cbrt()).powf(-9.3);
    let got = for_oil(BALL, 0.8, 0.1);
    assert!((got / by_hand - 1.0).abs() < 1e-3, "{got} {by_hand}");
    assert!((1.4..1.6).contains(&got), "{got}");
}

/// Half the speed below 1000 1/min asks for more oil than above.
#[test]
fn slow_bearings_need_thick_oil() {
    let at = |speed: f64| enough(speed, 100.0);
    assert!((at(10_000.0) - 4.5).abs() < 1e-9);
    assert!((at(999.9) / at(1000.0) - 1.0).abs() < 0.03);
    assert!(at(100.0) > 6.0 * at(1000.0));
}
