// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat flames against measured ones. Where the numbers come from is said in
//! `src/front/travel.rs`.

use kangal_burn::{flame_range, front, measured_flames, Feed, Front, Fuel, Steps};

const ATM: f64 = 101_325.0;
const BAR: f64 = 1e5;

const ALL: [(Fuel, Steps); 5] = [
    (Fuel::Kerosene, Steps::One),
    (Fuel::Methane, Steps::One),
    (Fuel::Methane, Steps::Two),
    (Fuel::Propane, Steps::One),
    (Fuel::Hydrogen, Steps::One),
];

/// `rich`: fuel over what burns wholly; `warm`, K, of fuel and air.
fn of(fuel: Fuel, rich: f64, warm: f64) -> Feed {
    Feed {
        fuel_temperature: warm,
        air_temperature: warm,
        ..Feed::new(fuel, 1.0 / rich)
    }
}

fn burning(fuel: Fuel, steps: Steps, rich: f64, warm: f64, pressure: f64) -> Front {
    front(&of(fuel, rich, warm), pressure, steps).unwrap()
}

/// 0.407 m/s: P. Dirrenberger and others, ASME paper GT2011-46312, 2011, table 2.
#[test]
fn a_flat_flame_of_propane() {
    let found = burning(Fuel::Propane, Steps::One, 1.0, 298.15, ATM);
    assert!((found.speed / 0.4073 - 1.0).abs() < 0.01, "{}", found.speed);
    // Some tenths of a millimetre.
    assert!(
        (1e-4..1e-3).contains(&found.thickness),
        "{}",
        found.thickness
    );
    // All that was fed has burnt behind it.
    let last = found.course.last().unwrap();
    assert!(last.fuel < 1e-3 && last.temperature > 2300.0, "{last:?}");
}

#[test]
fn just_enough_air_burns_as_fast_as_measured() {
    for (fuel, steps) in ALL {
        let set = measured_flames(fuel, steps);
        let own = set.iter().find(|m| m.rich == 1.0).unwrap();
        let found = burning(fuel, steps, own.rich, own.warm, ATM).speed;
        assert!(
            (found / own.speed - 1.0).abs() < 0.01,
            "{fuel:?} {steps:?}: {found} for {}",
            own.speed
        );
    }
}

/// Every mixture the factors are set to, and the settling of the steps between them.
#[test]
#[ignore = "two minutes: some seventy flames"]
fn every_mixture_burns_as_fast_as_measured() {
    for (fuel, steps) in ALL {
        let set = measured_flames(fuel, steps);
        for m in &set {
            let found = burning(fuel, steps, m.rich, m.warm, ATM).speed;
            assert!((found / m.speed - 1.0).abs() < 0.01, "{m:?}: {found}");
        }
        for pair in set.windows(2).filter(|p| p[0].warm == p[1].warm) {
            let between = 0.5 * (pair[0].rich + pair[1].rich);
            let found = burning(fuel, steps, between, pair[0].warm, ATM).speed;
            let mut ends = [pair[0].speed, pair[1].speed];
            ends.sort_by(f64::total_cmp);
            assert!(
                found > 0.9 * ends[0] && found < 1.25 * ends[1],
                "{pair:?}: {found}"
            );
        }
    }
}

/// States no factor was set to: warmer, lighter and heavier gas.
#[test]
fn other_states_are_met_as_far_as_is_said() {
    // The equation for kerosene over the warmth and the pressure.
    let kerosene = |warm: f64, bar: f64| 0.67 * (warm / 450.0).powf(1.76) * bar.powf(-0.15);
    let flames = [
        (ALL[0], 1.0, 400.0, 0.5 * BAR, kerosene(400.0, 0.5)),
        (ALL[0], 1.0, 480.0, BAR, kerosene(480.0, 1.0)),
        (ALL[0], 1.0, 450.0, 0.25 * BAR, kerosene(450.0, 0.25)),
        (ALL[0], 1.0, 473.0, 3.0 * BAR, 0.632),
        (ALL[0], 0.8, 473.0, 6.0 * BAR, 0.406),
        (ALL[0], 1.2, 473.0, 6.0 * BAR, 0.538),
        (ALL[1], 1.0, 300.0, 5.0 * ATM, 0.185),
        (ALL[1], 1.0, 300.0, 20.0 * ATM, 0.092),
        (ALL[2], 0.7, 298.0, 2.0 * ATM, 0.129),
        (ALL[2], 1.0, 300.0, 10.0 * ATM, 0.138),
        (ALL[2], 1.3, 300.0, 5.0 * ATM, 0.108),
        (
            ALL[2],
            1.0,
            500.0,
            ATM,
            0.363 * (500.0f64 / 298.0).powf(1.85),
        ),
        (ALL[3], 1.0, 300.0, 1.5 * BAR, 0.352),
        (
            ALL[3],
            1.0,
            500.0,
            ATM,
            0.402 * (500.0f64 / 300.0).powf(1.6),
        ),
        (ALL[4], 0.7, 473.0, BAR, 2.87),
        (ALL[4], 0.7, 473.0, 2.0 * BAR, 2.59),
        (
            ALL[4],
            1.8,
            473.0,
            ATM,
            3.1 * (473.0f64 / 300.0).powf(1.413),
        ),
    ];
    for ((fuel, steps), rich, warm, pressure, known) in flames {
        let range = flame_range(fuel, steps).unwrap();
        assert!(
            range.covers(&of(fuel, rich, warm), pressure),
            "{fuel:?} {rich} {warm}"
        );
        let found = burning(fuel, steps, rich, warm, pressure).speed;
        assert!(
            (found / known - 1.0).abs() < range.off,
            "{fuel:?} {steps:?} {rich} {warm} {pressure}: {found} for {known}"
        );
    }
}

#[test]
fn a_range_ends_where_nothing_was_measured() {
    let range = flame_range(Fuel::Kerosene, Steps::One).unwrap();
    let feed = of(Fuel::Kerosene, 1.0, 450.0);
    assert!(range.covers(&feed, ATM));
    assert!(!range.covers(&feed, 8.0 * ATM));
    assert!(!range.covers(&of(Fuel::Kerosene, 1.0, 300.0), ATM));
    assert!(!range.covers(&of(Fuel::Kerosene, 0.3, 450.0), ATM));
    let thin = Feed {
        oxygen: Some(0.17),
        ..feed
    };
    assert!(!range.covers(&thin, ATM));
    assert_eq!(flame_range(Fuel::Kerosene, Steps::Two), None);
}
