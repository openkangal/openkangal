// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gas that ignites and gas in a stirred vessel, against what has to come out.

use kangal_burn::{
    blow_out, flame, flame_complete, ignition, stirred, BurnError, Feed, Fuel, Steps,
};

const ATM: f64 = 101_325.0;

#[test]
fn a_long_stay_burns_as_the_flame_does() {
    let feed = Feed::new(Fuel::Methane, 1.25);
    let long = stirred(&feed, ATM, Steps::One, 1.0).unwrap().unwrap();
    let whole = flame_complete(&feed, ATM).unwrap();
    assert!((long.temperature - whole.temperature).abs() < 5.0);
    assert!(long.burnt > 0.99);
    // Two steps come nearer to a flame in which gases fall apart.
    let two = stirred(&feed, ATM, Steps::Two, 1.0).unwrap().unwrap();
    let settled = flame(&feed, ATM).unwrap();
    assert!(
        (two.temperature - settled.temperature).abs() < 60.0,
        "{two:?}"
    );
}

/// The heat set free warms what passes: power times stay is the heat of the fuel.
#[test]
fn power_and_stay_belong_together() {
    let feed = Feed::new(Fuel::Propane, 1.2);
    let s = stirred(&feed, ATM, Steps::One, 0.01).unwrap().unwrap();
    let density = s.mixture.density(s.temperature, ATM);
    let of_fuel = Fuel::Propane.lower_heat() * Fuel::Propane.gas().mass() / s.mixture.mass();
    let heat = s.power * s.stay / density;
    assert!((heat / (of_fuel * s.burnt) - 1.0).abs() < 1e-3);
}

#[test]
fn a_lean_flame_goes_out_sooner() {
    let shortest = |ratio, pressure| {
        let feed = Feed::new(Fuel::Propane, ratio);
        blow_out(&feed, pressure, Steps::One).unwrap()
    };
    let (rich, lean) = (shortest(1.0, ATM), shortest(1.8, ATM));
    // The same step written down apart from this program, with other tables of
    // the gases: 0.164 and 0.249 ms. A real lean flame suffers more; one step
    // with the order 1.65 of the oxygen, of which much is left, does not show it.
    // Next to going out 0.1 % of the temperature is 1 % of the rate.
    for (found, known) in [(rich, 1.6447e-4), (lean, 2.4918e-4)] {
        assert!((found.stay / known - 1.0).abs() < 0.03, "{found:?}");
    }
    // Just before it goes out a good part of the fuel passes unburnt.
    assert!(rich.burnt > 0.5 && rich.burnt < 0.95, "{rich:?}");
    // The order in all is 1.75: stays go with the pressure to -0.75.
    let pressed = shortest(1.0, 4.0 * ATM);
    let part = pressed.stay / rich.stay;
    assert!((part / 4f64.powf(-0.75) - 1.0).abs() < 0.02, "{part}");
    let gone = stirred(
        &Feed::new(Fuel::Propane, 1.0),
        ATM,
        Steps::One,
        0.5 * rich.stay,
    );
    assert_eq!(gone, Ok(None));
}

/// With more air than it needs the fuel is used up all but wholly: the last of it
/// must not stop the steps.
#[test]
fn a_lean_gas_that_stays_long_settles() {
    for (fuel, steps) in [
        (Fuel::Propane, Steps::One),
        (Fuel::Methane, Steps::One),
        (Fuel::Methane, Steps::Two),
    ] {
        for ratio in [1.02, 1.2, 1.8] {
            let feed = Feed::new(fuel, ratio);
            for stay in [0.1, 1.0, 10.0] {
                let s = stirred(&feed, ATM, steps, stay).unwrap().unwrap();
                assert!(s.burnt > 0.999 && s.burnt <= 1.0, "{ratio} {stay} {s:?}");
            }
        }
    }
    let least = blow_out(&Feed::new(Fuel::Propane, 1.2), ATM, Steps::One).unwrap();
    // The same steps written down apart from this program: 0.149 ms.
    assert!((least.stay / 1.4926e-4 - 1.0).abs() < 0.01, "{least:?}");
}

#[test]
fn warmer_gas_ignites_sooner() {
    let after = |t: f64, pressure| {
        let feed = Feed {
            fuel_temperature: t,
            air_temperature: t,
            ..Feed::new(Fuel::Propane, 1.0)
        };
        ignition(&feed, pressure, Steps::One, 1.0).unwrap()
    };
    let (cool, warm) = (after(1000.0, ATM), after(1200.0, ATM));
    let (a, b) = (cool.after.unwrap(), warm.after.unwrap());
    // The rate rises by exp(15 098 K (1/1000 - 1/1200)) = 12.4, but warmer gas is
    // thinner, 1.2^0.75 = 1.15, and has to warm by more, about T² / 15 098 K, until the
    // rate has grown e-fold: 1.44. Left is 7.5, less what is burnt until then.
    // The same step followed apart from this program: 0.7027 and 0.1102 ms.
    for (found, known) in [(a, 7.027e-4), (b, 1.1022e-4)] {
        assert!((found / known - 1.0).abs() < 0.01, "{a} {b}");
    }
    let end = cool.course.last().unwrap()[1];
    assert!(end > 2700.0, "{end}");
    assert_eq!(after(400.0, ATM).after, None);
}

#[test]
fn fuels_without_rates_say_so() {
    let feed = Feed::new(Fuel::Hydrogen, 1.0);
    let found = stirred(&feed, ATM, Steps::Two, 1.0);
    assert_eq!(found, Err(BurnError::NoRates));
}
