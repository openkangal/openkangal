// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flames against published values.
//!
//! O. A. Marzouk, "Adiabatic Flame Temperatures for Oxy-Methane, Oxy-Hydrogen,
//! Air-Methane, and Air-Hydrogen Stoichiometric Combustion using the NASA CEARUN Tool,
//! GRI-Mech 3.0 Reaction Mechanism, and Cantera Python Package", Engineering,
//! Technology & Applied Science Research 13(4), 2023, tables I to VIII: 298.15 K,
//! 1 atm, air of 78 % N2, 21 % O2 and 1 % Ar.

use kangal_burn::{flame, flame_complete, Feed, Fuel, Gas};

const ATM: f64 = 101_325.0;

fn with(fuel: Fuel, oxygen: Option<f64>) -> Feed {
    Feed {
        oxygen,
        ..Feed::new(fuel, 1.0)
    }
}

#[test]
fn flames_are_as_hot_as_published() {
    // Whole burning; at rest with itself; how far the two sources of the paper lie
    // apart, which use other data for the gases.
    for (fuel, oxygen, whole, settled) in [
        (Fuel::Methane, None, 2326.35, 2224.25),
        (Fuel::Hydrogen, None, 2520.33, 2378.62),
        (Fuel::Methane, Some(1.0), 5166.47, 3050.12),
        (Fuel::Hydrogen, Some(1.0), 4930.56, 3074.51),
    ] {
        let feed = with(fuel, oxygen);
        let found = flame_complete(&feed, ATM).unwrap().temperature;
        // Above 3500 K data of water differ by a percent.
        let apart = if whole > 3500.0 { 0.01 * whole } else { 5.0 };
        assert!((found - whole).abs() < apart, "{fuel:?} {found} {whole}");
        let found = flame(&feed, ATM).unwrap().temperature;
        assert!((found - settled).abs() < 5.0, "{fuel:?} {found} {settled}");
    }
}

#[test]
fn a_flame_with_much_air_does_not_fall_apart() {
    let feed = Feed::new(Fuel::Propane, 3.0);
    let (a, b) = (
        flame(&feed, ATM).unwrap(),
        flame_complete(&feed, ATM).unwrap(),
    );
    assert!((a.temperature - b.temperature).abs() < 3.0);
    // Pressure keeps hot gases together.
    let feed = Feed::new(Fuel::Propane, 1.0);
    let (low, high) = (
        flame(&feed, ATM).unwrap(),
        flame(&feed, 20.0 * ATM).unwrap(),
    );
    assert!(high.temperature > low.temperature + 30.0);
    assert!(high.mixture.share(Gas::CarbonMonoxide) < 0.6 * low.mixture.share(Gas::CarbonMonoxide));
}

/// The hottest flame has a little less air than would burn all.
#[test]
fn the_hottest_flame_is_a_little_rich() {
    for fuel in Fuel::ALL {
        let hot = |ratio| flame(&Feed::new(fuel, ratio), ATM).unwrap().temperature;
        assert!(hot(0.96) > hot(1.1), "{fuel:?}");
        assert!(hot(0.96) > hot(0.8), "{fuel:?}");
    }
}

#[test]
fn lost_heat_and_warm_air_are_felt() {
    let plain = Feed::new(Fuel::Methane, 2.0);
    let warm = Feed {
        air_temperature: 598.15,
        ..plain
    };
    let lost = Feed { lost: 0.2, ..plain };
    let t = |f: &Feed| flame(f, ATM).unwrap().temperature;
    // Warm air passes on most of its 300 K.
    let gain = t(&warm) - t(&plain);
    assert!((190.0..290.0).contains(&gain), "{gain}");
    let missing = t(&plain) - t(&lost);
    assert!((180.0..280.0).contains(&missing), "{missing}");
}
