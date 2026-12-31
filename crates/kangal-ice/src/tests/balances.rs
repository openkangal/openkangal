// SPDX-License-Identifier: AGPL-3.0-or-later
//! The worked case B.2 of NASA/CR-2004-212875 (a profile of 36 in, 200 mph, 266.28 K, 94920 Pa,
//! 0.25 g/m³ of drops of 20 µm), and what follows from its balance by hand.

use crate::*;

const FAR: f64 = 94_920.0;
const SPEED: f64 = 89.408;
const AIR_AT: f64 = -6.872_222_222_222_206;
const NOSE: Nose = Nose {
    diameter: 0.0316 * 0.9144,
    speed: SPEED,
};
/// The rod that catches as this wing: twice as thick as its nose.
const ROD: Nose = Nose {
    diameter: 2.0 * NOSE.diameter,
    ..NOSE
};
const SIZE: f64 = 20e-6;
const CLOUD: f64 = 0.25e-3;

fn far(t: f64) -> Air {
    Air::at(t, FAR)
}

fn lands() -> f64 {
    CLOUD * SPEED * ROD.catches(SIZE, &far(AIR_AT))
}

/// The nose in air of `t` °C, its film told for a wall of `wall` °C.
fn nose(t: f64, wall: f64) -> Spot {
    let layer = far(0.5 * (t + wall));
    let film = NOSE.film(&layer);
    let pressure = FAR + 0.5 * far(AIR_AT).density * SPEED * SPEED;
    Spot {
        lands: lands(),
        cloud: t,
        speed: SPEED,
        film,
        soaks: layer.soaks(film),
        by_air: t + 0.5 * SPEED * SPEED / HEAT_OF_AIR,
        pressure,
        moist: Spot::moisture(1.0, t, pressure, FAR),
        ..Spot::default()
    }
}

fn near(is: f64, wanted: f64, part: f64) {
    assert!((is / wanted - 1.0).abs() < part, "{is} for {wanted}");
}

#[test]
fn the_worked_case_of_a_nose() {
    let air = far(AIR_AT);
    near(air.viscosity, 1.68139e-5, 1e-5);
    near(air.density, 1.24206, 1e-5);
    near(ROD.inertia(SIZE, &air), 4.0895, 1e-4);
    near(ROD.slowed(SIZE, &air), 1.3806, 1e-4);
    near(ROD.catches(SIZE, &air), 0.62894, 1e-4);
    let spot = nose(AIR_AT, 0.0);
    near(spot.film, 356.760_413, 1e-6);
    near(spot.soaks, 0.384_994_587, 1e-6);
    let f = spot.settle();
    assert_eq!(f.at, 0.0);
    near(f.ice, 0.008_218_260_7, 1e-5);
    near(f.runs_on, 0.005_297_351_7, 1e-5);
    near(f.dries, 0.000_542_416_56, 1e-5);
    // No drop strikes a rod that is this large: 0.1182 is below 1/8.
    let blunt = Nose {
        diameter: 2.0,
        ..NOSE
    };
    assert_eq!(blunt.catches(SIZE, &air), 0.0);
}

/// By hand from what comes in and goes out: at -10 °C the wall gets 0.141 °C cold, whether the
/// water that dries freezes before or not.
#[test]
fn colder_air_leaves_less_water() {
    for (t, at, ice) in [
        (-2.0, 0.451_011_47, 0.0),
        (-5.0, 0.0, 0.004_819_679_1),
        (-10.0, -0.141_019_45, 0.013_332_701_96),
        (-20.0, -8.496_079_78, 0.013_663_381_99),
        (-30.0, -17.719_552_4, 0.013_878_772_26),
    ] {
        let f = nose(t, 0.0).settle();
        assert!((f.at - at).abs() < 1e-5, "{t}: {f:?}");
        assert!((f.ice - ice).abs() < 1e-8, "{t}: {f:?}");
        let whole = f.ice + f.runs_on + f.dries;
        near(whole, lands(), 1e-12);
    }
}

/// 20 mm that catch, then none does: all water is frozen or dried a little behind.
#[test]
fn a_strip_runs_dry_where_it_does_by_hand() {
    const LONG: f64 = 5e-4;
    let place = |k: usize| Place {
        spot: Spot {
            lands: if k < 40 { lands() } else { 0.0 },
            ..nose(AIR_AT, 0.0)
        },
        area: LONG,
        next: if k + 1 < 200 {
            vec![(k + 1, 1.0)]
        } else {
            Vec::new()
        },
        ..Place::default()
    };
    let places: Vec<Place> = (0..200).map(place).collect();
    let ran = run(&places);
    near(ran.lands, 2.811_606e-4, 1e-5);
    near(ran.ice + ran.dries, ran.lands, 1e-12);
    assert_eq!((ran.gathers, ran.circles), (0.0, 0.0));
    let last = ran.found.iter().rposition(|f| f.runs_on > 0.0).unwrap();
    // The place after it takes the rest: by hand at 33.747 mm.
    let dry = (last + 2) as f64 * LONG;
    assert!((0.033_747..0.034_3).contains(&dry), "{dry}");
}

/// Two places that hand each other half of their water; what is left goes on.
#[test]
fn circles_lose_nothing() {
    let mut places = vec![
        Place {
            spot: nose(-3.0, 0.0),
            area: 1.0,
            ..Place::default()
        };
        3
    ];
    places[0].next = vec![(1, 1.0)];
    places[1].next = vec![(0, 0.5), (2, 0.5)];
    let ran = run(&places);
    let told = ran.ice + ran.dries + ran.gathers + ran.circles;
    near(told, ran.lands, 1e-12);
    assert!(ran.circles.abs() < 1e-3 * ran.lands, "{ran:?}");
}

#[test]
fn a_heater_that_keeps_the_nose_wet() {
    let spot = nose(-10.0, 2.0);
    near(spot.film, 356.830_357, 1e-6);
    let (found, heat) = spot.kept(2.0);
    near(heat, 5940.0856, 1e-6);
    near(found.dries, 9.688_596e-4, 1e-6);
    assert_eq!(found.ice, 0.0);
    // The same heat gives the same wall.
    let back = Spot { heat, ..spot }.settle();
    assert!((back.at - 2.0).abs() < 1e-6, "{back:?}");
    // Nine times as much dries it on the spot.
    let hot = Spot {
        heat: 1.0001 * 53_091.5,
        ..spot
    };
    let f = hot.settle();
    assert!(f.runs_on < 1e-9 && (f.at - 36.673).abs() < 0.02, "{f:?}");
}
