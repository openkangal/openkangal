// SPDX-License-Identifier: AGPL-3.0-or-later
//! Against the check values printed in the releases of IAPWS and the NIST Chemistry WebBook.

use super::*;

fn near(found: f64, known: f64, part: f64) {
    assert!(
        (found - known).abs() <= part * known.abs(),
        "{found} instead of {known}"
    );
}

/// Volume, enthalpy, entropy and heat capacity at K and MPa.
#[test]
fn water_and_steam_as_printed() {
    let all = [
        (
            300.0,
            3.0,
            true,
            [1.002_151_68e-3, 115.331_273, 0.392_294_792, 4.173_012_18],
        ),
        (
            300.0,
            80.0,
            true,
            [9.711_808_94e-4, 184.142_828, 0.368_563_852, 4.010_089_87],
        ),
        (
            500.0,
            3.0,
            true,
            [1.202_418_00e-3, 975.542_239, 2.580_419_12, 4.655_806_82],
        ),
        (
            300.0,
            0.0035,
            false,
            [39.491_386_6, 2549.911_45, 8.522_389_67, 1.913_001_62],
        ),
        (
            700.0,
            0.0035,
            false,
            [92.301_589_8, 3335.683_75, 10.174_999_6, 2.081_412_74],
        ),
        (
            700.0,
            30.0,
            false,
            [5.429_466_19e-3, 2631.494_74, 5.175_402_98, 10.350_509_2],
        ),
    ];
    for (t, p, liquid, [v, h, s, cp]) in all {
        let f = water::phase(p * 1e6, t, liquid);
        near(f.volume, v, 1e-8);
        near(f.enthalpy, 1000.0 * h, 1e-8);
        near(f.entropy, 1000.0 * s, 1e-8);
        near(f.heat, 1000.0 * cp, 1e-8);
    }
}

#[test]
fn water_boils_where_it_is_printed() {
    let water = RealFluid::Water;
    for (t, p) in [
        (300.0, 3.536_589_41e-3),
        (500.0, 2.638_897_76),
        (600.0, 12.344_314_6),
    ] {
        near(water.boils_under(t).unwrap(), 1e6 * p, 1e-8);
    }
    for (p, t) in [(0.1, 372.755_919), (1.0, 453.035_632), (10.0, 584.149_488)] {
        near(water.edges(1e6 * p).liquid.temperature, t, 1e-8);
    }
}

#[test]
fn water_flows_and_leads_heat_as_printed() {
    let at = |t: f64, density: f64| {
        water::moves(&Phase {
            temperature: t,
            volume: 1.0 / density,
            enthalpy: 0.0,
            entropy: 0.0,
            heat: 1.0,
        })
    };
    near(at(298.15, 998.0)[0], 889.735_100e-6, 1e-7);
    near(at(873.15, 100.0)[0], 35.802_262e-6, 1e-7);
    near(at(298.15, 998.0)[1], 0.607_712_868, 1e-7);
    near(at(873.15, 1e-9)[1], 0.079_103_465_9, 1e-7);
}

/// By pressure and heat content: below, within and above boiling; and wet steam that is
/// throttled dries.
#[test]
fn water_by_its_heat() {
    let water = RealFluid::Water;
    let wet = water.at_enthalpy(1e6, 1500e3);
    near(wet.vapour, 0.366_016_543, 1e-7);
    near(wet.density, 13.917_970_8, 1e-7);
    assert!(wet.is_wet() && wet.inside);
    let dry = water.at_enthalpy(1e6, 3000e3);
    near(dry.temperature, 549.121_745, 1e-8);
    near(dry.density, 4.065_515_49, 1e-7);
    let cold = water.at_enthalpy(1e6, 500e3);
    near(cold.temperature, 392.125_399, 1e-8);
    near(cold.density, 944.331_405, 1e-7);
    let throttled = water.at_enthalpy(1e5, 2_736_830.804);
    near(throttled.temperature, 403.206_995, 1e-8);
    assert_eq!(throttled.vapour, 1.0);
    // Steam of 300 °C expands without losses from 1 MPa to 10 kPa.
    let hot = water.at_temperature(1e6, 573.15);
    let out = water.at_entropy(1e4, hot.entropy);
    near(out.vapour, 0.863_436_645, 1e-6);
    near(out.enthalpy, 2_257_217.2, 1e-6);
}

/// The same state by each of its values, on both sides of the line and far above it.
#[test]
fn every_way_to_a_state_is_the_same() {
    for (fluid, all) in [
        (
            RealFluid::Water,
            [[3e6, 320.0], [2e5, 800.0], [5e7, 500.0], [5e7, 1000.0]],
        ),
        (
            RealFluid::R134a,
            [[1e6, 290.0], [1e6, 350.0], [2e5, 220.0], [3e6, 440.0]],
        ),
    ] {
        for [p, t] in all {
            let a = fluid.at_temperature(p, t);
            assert!(a.inside, "{p} {t}");
            for b in [
                fluid.at_enthalpy(p, a.enthalpy),
                fluid.at_entropy(p, a.entropy),
            ] {
                near(b.temperature, t, 1e-8);
                near(b.density, a.density, 1e-7);
            }
        }
    }
}

#[test]
fn a_state_out_of_reach_says_so() {
    let water = RealFluid::Water;
    assert!(!water.at_temperature(1e5, 1200.0).inside);
    assert!(!water.at_temperature(1e5, 250.0).inside);
    assert!(!water.at_temperature(2.2e7, 650.0).inside);
    assert!(!water.at_temperature(2e8, 300.0).inside);
    let cold = RealFluid::R134a;
    assert!(!cold.at_temperature(4.5e6, 380.0).inside);
    // No step where the formulas end: a search feels its way back.
    let [a, b] = [1073.14, 1073.16].map(|t| water.at_temperature(1e5, t).enthalpy);
    assert!(b > a && b - a < 100.0);
}

/// Pressure, densities and heat of boiling.
#[test]
fn the_refrigerant_as_in_the_book() {
    let cold = RealFluid::R134a;
    for (t, p, liquid, vapour, [a, b]) in [
        (
            270.0,
            0.260_824e6,
            1305.112,
            12.9085,
            [195.780e3, 396.753e3],
        ),
        (
            280.0,
            0.372_708e6,
            1271.788,
            18.2280,
            [209.267e3, 402.544e3],
        ),
        (
            300.0,
            0.702_821e6,
            1199.666,
            34.1928,
            [237.188e3, 413.264e3],
        ),
    ] {
        let found = cold.boils_under(t).unwrap();
        near(found, p, 1e-5);
        let e = cold.edges(found);
        near(e.liquid.temperature, t, 1e-6);
        near(1.0 / e.liquid.volume, liquid, 1e-5);
        near(1.0 / e.vapour.volume, vapour, 1e-5);
        near(e.liquid.enthalpy, a, 1e-4);
        near(e.vapour.enthalpy, b, 1e-4);
    }
    near(cold.at_temperature(1e6, 350.0).enthalpy, 459_128.2, 1e-6);
    near(cold.at_temperature(1e6, 290.0).density, 1239.265_31, 1e-6);
}

/// Vapour of the boiling line has the viscosity of the line, and none jumps beside it.
#[test]
fn the_refrigerant_moves() {
    let cold = RealFluid::R134a;
    let p = cold.boils_under(300.05).unwrap();
    let [liquid, vapour] = cold.boiling(p, 0.5).both_move();
    near(liquid[0], 190.33e-6, 2e-3);
    near(vapour[0], 11.773e-6, 5e-3);
    near(vapour[1], 0.014_017, 5e-3);
    let warm = |t: f64| cold.at_temperature(p, t).moves()[0];
    assert!(warm(330.0) > warm(310.0));
    near(warm(310.001), warm(310.0), 1e-4);
}
