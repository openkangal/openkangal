// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every formula with an example whose numbers were worked out by hand, or
//! against another way to the same number.

use super::*;
use std::f64::consts::PI;

/// The outputs of formula `id` with these inputs, the others as usual.
pub(crate) fn solved(id: &str, given: &[(&str, f64)]) -> Vec<f64> {
    let f = formula(id).expect(id);
    let mut values = f.usual();
    for (input, v) in given {
        let at = f.inputs.iter().position(|i| i.id == *input);
        values[at.unwrap_or_else(|| panic!("{id} has no {input}"))] = *v;
    }
    f.solve(&values)
        .unwrap_or_else(|| panic!("{id}: {values:?}"))
}

#[track_caller]
pub(crate) fn near(found: f64, expected: f64, part: f64) {
    let off = (found - expected).abs() / expected.abs();
    assert!(off < part, "{found}, expected {expected}");
}

#[test]
fn every_formula_has_an_own_id_a_source_and_usable_usual_values() {
    let mut ids: Vec<&str> = all().map(|f| f.id).collect();
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count);
    for f in all() {
        let out = f.solve(&f.usual());
        assert!(out.is_some(), "{} has no usual result", f.id);
        assert!(!f.source.is_empty() && !f.assumes.is_empty(), "{}", f.id);
        for i in f.inputs {
            if let Some((choice, _)) = i.only {
                let of = f.inputs.iter().find(|o| o.id == choice);
                assert!(matches!(of.map(|o| o.typed), Some(Typed::Choice(_))));
            }
        }
    }
}

#[test]
fn a_value_that_makes_no_case_gives_nothing() {
    let f = formula("cylinder").unwrap();
    let mut values = f.usual();
    values[2] = 100.0; // The bore is wider than the outside.
    assert!(f.solve(&values).is_none());
    values[2] = -1.0;
    assert_eq!(f.unusable(&values).map(|i| i.id), Some("inner"));
}

#[test]
fn bar_of_100_mm2() {
    let out = solved(
        "bar",
        &[("force", 21_000.0), ("area", 100.0), ("length", 1000.0)],
    );
    near(out[0], 210.0, 1e-12);
    near(out[1], 1.0, 1e-12);
}

#[test]
fn beams_of_20_by_10() {
    // I = 20 * 10^3 / 12 = 1666.67 mm4; F L^3 / (E I) = 0.34286 mm.
    let of = |supports: f64| {
        let given = [("supports", supports), ("force", 120.0), ("length", 100.0)];
        solved("beam", &given)
    };
    let one = 120.0 * 1e6 / (210_000.0 * 5000.0 / 3.0);
    let shear = 120.0 * 100.0 / (210_000.0 / 2.6 * 200.0 * 13.0 / 15.3);
    let expected = [
        (36.0, one / 3.0 + shear),
        (18.0, one / 8.0 + shear / 2.0),
        (9.0, one / 48.0 + shear / 4.0),
        (4.5, 5.0 * one / 384.0 + shear / 8.0),
        (4.5, one / 192.0 + shear / 4.0),
        (3.0, one / 384.0 + shear / 8.0),
    ];
    for (i, (stress, way)) in expected.into_iter().enumerate() {
        let out = of(i as f64);
        near(out[0], stress, 1e-12);
        near(out[1], way, 1e-12);
    }
}

#[test]
fn a_tube_is_the_outer_round_less_the_inner_one() {
    let given = [
        ("section", 2.0),
        ("outer", 20.0),
        ("inner", 16.0),
        ("force", 100.0),
    ];
    // I = pi / 64 (160000 - 65536) = 4637.0 mm4; M = 10000 N mm.
    near(solved("beam", &given)[0], 10_000.0 * 10.0 / 4636.99, 1e-5);
}

#[test]
fn the_steel_cantilever_of_100_by_10_swings_at_836_hz() {
    // sqrt(E I / (rho A)) = sqrt(210000 * 100 / 12 / 7.85e-9) = 1.49309e7.
    let out = solved("beam_frequency", &[("length", 100.0)]);
    near(out[0], 3.516_015 / (2.0 * PI * 1e4) * 1.493_085e7, 1e-5);
    near(out[0], 835.5, 1e-3);
    // On two supports the same beam: pi / 2 L^-2 sqrt(...).
    let out = solved("beam_frequency", &[("length", 100.0), ("supports", 1.0)]);
    near(out[0], PI / 2.0 * 1e-4 * 1.493_085e7, 1e-5);
}

#[test]
fn a_shaft_of_20_with_100_nm() {
    // J = pi 20^4 / 32 = 15708 mm4; 16 T / (pi d^3) = 63.662 MPa.
    let out = solved("shaft", &[("length", 200.0)]);
    near(out[0], 63.662, 1e-5);
    near(out[2], 1e5 * 200.0 / (80_769.23 * 15_707.963), 1e-6);
}

#[test]
fn round_plates_of_100_by_5() {
    // p r^2 / t^2 = 10 MPa; D = 210000 * 125 / 10.92 = 2.40385e6 N mm.
    let held = solved("round_plate", &[]);
    near(held[0], 7.5, 1e-12);
    near(held[1], 0.1 * 6.25e6 / (64.0 * 2.403_846e6), 1e-6);
    let supported = solved("round_plate", &[("edge", 1.0)]);
    near(supported[0], 12.375, 1e-12);
    near(supported[1] / held[1], 5.3 / 1.3, 1e-9);
}

#[test]
fn square_plates_have_the_numbers_of_the_book() {
    // Timoshenko: supported square, w = 0.00406 q a^4 / D, M = 0.0479 q a^2.
    let square = [("edge", 1.0), ("length", 100.0), ("width", 100.0)];
    let out = solved("rectangular_plate", &square);
    near(out[0], 6.0 * 0.0479 * 0.1 * 1e4 / 25.0, 2e-3);
    near(out[1], 0.004_062 * 0.1 * 1e8 / 2.403_846e6, 1e-3);
    // Two by one: 0.01013 and 0.1017.
    let out = solved("rectangular_plate", &[("edge", 1.0)]);
    near(out[0], 6.0 * 0.1017 * 0.1 * 1e4 / 25.0, 2e-3);
    near(out[1], 0.010_13 * 0.1 * 1e8 / 2.403_846e6, 1e-3);
    // Held: a very long plate is a beam held at both ends, p b^2 / (2 t^2).
    let long = solved("rectangular_plate", &[("length", 5000.0)]);
    near(long[0], 0.5 * 0.1 * 400.0, 1e-12);
    // Its deflection p b^4 / (384 D) in the numbers of the table.
    near(long[1], 0.1 * 1e8 / (384.0 * 2.403_846e6), 5e-3);
    let square = solved("rectangular_plate", &[("length", 100.0)]);
    near(square[1], 0.001_26 * 0.1 * 1e8 / 2.403_846e6, 5e-3);
}

#[test]
fn a_hole_of_a_fifth_of_the_width() {
    // Net 10000 / (40 * 5) = 50 MPa; with x = 0.8 the factor is
    // 2 + 0.2272 - 0.384 + 0.67584 (the curve of the chart reads 2.51).
    let out = solved("hole", &[]);
    near(out[0], 50.0, 1e-12);
    near(out[1], 2.51904, 1e-9);
    near(out[2], 125.952, 1e-9);
    // A small hole in a wide plate has 3.
    let small = solved("hole", &[("width", 1e6), ("diameter", 1.0)]);
    near(small[1], 3.0, 2e-3);
}

#[test]
fn a_cylinder_twice_as_wide_outside() {
    // ro = 2 ri: hoop = 5/3 p, axial = 1/3 p.
    let given = [("pressure", 30.0), ("inner", 50.0), ("outer", 100.0)];
    let open = solved("cylinder", &given);
    near(open[0], 50.0, 1e-12);
    near(open[1], -30.0, 1e-12);
    near(open[2], (2500.0f64 + 1500.0 + 900.0).sqrt(), 1e-12);
    near(open[3], 25.0 / 210_000.0 * 59.0, 1e-12);
    let closed = solved("cylinder", &[&given[..], &[("ends", 1.0)]].concat());
    // 3 / 4 of the difference squared: sqrt(3) p k^2 / (k^2 - 1).
    near(closed[2], 3f64.sqrt() * 30.0 * 4.0 / 3.0, 1e-12);
    // Pressure from outside alone squeezes by 2 ro^2 / (ro^2 - ri^2).
    let outside = [
        ("pressure", 0.0),
        ("outside", 30.0),
        ("inner", 50.0),
        ("outer", 100.0),
    ];
    near(solved("cylinder", &outside)[0], -80.0, 1e-12);
}

#[test]
fn a_press_fit_of_one_material_has_the_short_formula() {
    // Solid shaft: p = E i / (2 d) (1 - d^2 / D^2) = 78.75 MPa.
    let out = solved("press_fit", &[]);
    near(out[0], 210_000.0 * 0.03 / 60.0 * 0.75, 1e-12);
    near(out[1], 78.75 * 5.0 / 3.0, 1e-12);
    near(out[3], 0.12 * 78.75 * PI * 900.0, 1e-12);
}

#[test]
fn a_bent_pipe_carries_most_outside_and_a_cast_one_inside() {
    let small = [
        ("pressure", 10.0),
        ("outer", 20.0),
        ("wall", 2.0),
        ("radius", 40.0),
    ];
    // Straight: p r / t = 45 MPa; r / (2 R) = 0.1125.
    // Walls 2 * 40 / (40 + 9) outside and 2 * 40 / (40 - 9) inside.
    let bent = solved("pipe_bend", &small);
    let walls = [80.0 / 49.0, 80.0 / 31.0];
    for (got, wanted) in bent.into_iter().zip([walls[0], walls[1], 50.0625, 39.9375]) {
        near(got, wanted, 1e-12);
    }
    let cast = solved("pipe_bend", &[&small[..], &[("made", 1.0)]].concat());
    near(cast[2], 45.0 * 89.0 / 98.0, 1e-12);
    near(cast[3], 45.0 * 71.0 / 62.0, 1e-12);
    let straight = solved("pipe_bend", &[&small[..3], &[("radius", 1e9)]].concat());
    near(straight[2], 45.0, 1e-7);
}

#[test]
fn a_hose_in_a_u() {
    let of = |length, distance| solved("hose_u", &[("length", length), ("distance", distance)]);
    let long = of(400.0, 200.0);
    near(long[0], 84.2335, 1e-6);
    near(long[2], 600.6038, 1e-5);
    near(of(500.0, 260.0)[0], 110.684, 1e-5);
    // Half a circle has one radius.
    near(of(100.0 * PI, 200.0)[2], 100.0, 1e-6);
    let f = formula("hose_u").unwrap();
    // 2.18844 times the distance is the longest.
    assert!(f.solve(&[437.6, 200.0]).is_some() && f.solve(&[437.8, 200.0]).is_none());
}

#[test]
fn a_steel_disc_of_200_at_1000_per_second() {
    // rho w^2 R^2 = 7.85e-9 * 1e6 * 1e4 = 78.5 MPa.
    let turning = ("speed", 1000.0 * 60.0 / (2.0 * PI));
    let full = solved("spinning", &[turning]);
    near(full[0], 3.3 / 8.0 * 78.5, 1e-12);
    // A very small bore doubles the stress in the middle.
    let pierced = solved("spinning", &[turning, ("kind", 1.0), ("inner", 1e-6)]);
    near(pierced[0] / full[0], 2.0, 1e-9);
    near(pierced[1] / full[1], 1.0, 1e-9);
    // A disc that is hardly more than its rim is a ring.
    let rim = [("inner", 199.8)];
    let disc = solved("spinning", &[&rim[..], &[("kind", 1.0)]].concat());
    let ring = solved("spinning", &[&rim[..], &[("kind", 2.0)]].concat());
    near(disc[0], ring[0], 2e-3);
    near(disc[1], ring[1], 3e-3);
}

#[test]
fn an_m10_bolt_has_58_mm2() {
    let out = solved("bolt", &[("shear", 5000.0)]);
    near(out[0], 57.99, 1e-3);
    near(out[1], 172.4, 1e-3);
    near(
        out[3],
        (172.4f64.powi(2) + 3.0 * 86.2f64.powi(2)).sqrt(),
        1e-3,
    );
}

#[test]
fn a_hinged_column_of_20_by_10() {
    // pi^2 * 210000 * 1666.67 / 500^2 = 13817 N.
    let out = solved("column", &[("ends", 1.0)]);
    near(out[0], 13_817.4, 1e-4);
    near(out[2], 500.0 / (10.0 / 12f64.sqrt()), 1e-12);
    // One end free carries a quarter, both held four times as much.
    near(solved("column", &[])[0], out[0] / 4.0, 1e-12);
    near(solved("column", &[("ends", 3.0)])[0], out[0] * 4.0, 1e-12);
}

#[test]
fn a_steel_ball_of_10_with_100_n() {
    // E' = 115385 MPa: a = (3 * 100 * 5 / (4 * 115385))^(1/3) = 0.14812 mm.
    let out = solved("ball", &[]);
    near(out[0], 0.148_12, 1e-4);
    near(out[1], 2176.0, 1e-3);
    // The pressure adds up to the force: 2/3 p0 pi a^2.
    near(2.0 / 3.0 * out[1] * PI * out[0] * out[0], 100.0, 1e-12);
}

#[test]
fn a_crack_through_a_wide_plate() {
    // 100 MPa and 20 mm: K = 100 sqrt(0.01 pi) = 17.72 MPa.m^0.5.
    let given = [
        ("shape", 5.0),
        ("length", 10.0),
        ("width", 1e5),
        ("toughness", 35.449),
    ];
    let out = solved("crack", &given);
    near(out[0], 17.7245, 1e-4);
    near(out[1], 2.0, 1e-4);
    // One longer than the plate is wide is no case.
    let f = formula("crack").unwrap();
    let mut values = f.usual();
    values[4] = 60.0;
    assert!(f.solve(&values).is_none());
    values[4] = 30.0;
    assert_eq!(f.doubts(&values).len(), 1);
}

#[test]
fn a_kilogram_on_1000_n_per_mm() {
    near(solved("one_mass", &[])[0], 159.155, 1e-5);
}

#[test]
fn a_stocky_beam_says_so() {
    let f = formula("beam").unwrap();
    let mut values = f.usual();
    values[2] = 40.0;
    assert_eq!(f.doubts(&values).len(), 1);
    values[2] = 400.0;
    assert!(f.doubts(&values).is_empty());
}

/// The example of M. Osterman (2018): a factor of 4.77.
#[test]
fn a_test_of_solder_carried_over_to_use() {
    let out = solved("solder_test", &[("rule", 3.0)]);
    near(out[0], 4.77, 0.003);
    near(out[1], 1000.0 * out[0], 1e-12);
    near(out[2], out[1] / 365.25, 1e-12);
    let f = formula("solder_test").unwrap();
    assert!(f.doubts(&f.usual()).is_empty());
}

#[test]
fn bars_loops_and_coils() {
    let out = solved("bar_inductance", &[]);
    near(out[0], 66.909_26, 1e-6);
    near(out[1], 46.142_27, 1e-6);
    near(out[2], 41.533_98, 1e-6);
    near(solved("loop_inductance", &[])[0], 49.407_85, 1e-6);
    let aside = solved("loop_inductance", &[("aside", 50.0)]);
    near(aside[0], 41.995_74, 1e-6);
    let out = solved("wireless_share", &[]);
    near(out[0], 90.487_5, 1e-6);
    near(out[1], 20.024_98, 1e-6);
}

#[test]
fn a_gap_of_air_and_one_by_two_constants() {
    let one_bar = [("pressure", 0.1)];
    let out = solved("gas_gap", &one_bar);
    near(out[0], 4.388_125, 1e-5);
    // 1 kPa over 10 mm.
    let thin = [("gas", 1.0), ("pressure", 0.001), ("long", 10.0)];
    near(solved("gas_gap", &thin)[0], 0.857_2, 1e-4);
    let f = formula("gas_gap").unwrap();
    assert!(f.doubts(&f.usual()).is_empty());
}

#[test]
fn liquid_and_gas_together() {
    near(solved("gas_cushion", &[])[1], 0.527_015, 1e-5);
    near(solved("gas_cushion", &[("power", 1.0)])[1], 0.623_572, 1e-5);
    let out = solved("weir", &[]);
    near(out[0], 144.841, 1e-5);
    near(out[1], 128.851, 1e-5);
    near(solved("bubble_share", &[])[0], 6.369, 1e-4);
    let out = solved("settling", &[("crowd", 30.0)]);
    near(out[0], 24.822, 1e-4);
    near(out[1], 9.646, 1e-3);
    near(out[2], 4.954_5, 1e-3);
}

#[test]
fn fronts_that_boil_and_melt() {
    let out = solved("moving_front", &[]);
    near(out[2], 0.066_960, 1e-4);
    near(out[0], 0.605_813, 1e-4);
    near(out[1], 0.302_906_5, 1e-4);
    near(
        solved("moving_front", &[("hotter", 50.0)])[0],
        1.346_669,
        1e-4,
    );
    let metal = [
        ("time", 100.0),
        ("conductivity", 32.0),
        ("density", 6093.0),
        ("capacity", 381.5),
        ("latent", 80.16),
    ];
    let out = solved("moving_front", &metal);
    near(out[2], 0.153_058, 1e-4);
    near(out[0], 11.357_9, 1e-4);
}

#[test]
fn waves_a_pile_and_a_line() {
    // The lengths with 9.80665 instead of 9.81 m/s2: a little shorter in deep water.
    let out = solved("water_wave", &[("deep", 1e6)]);
    near(out[0], 156.131 * 9.806_65 / 9.81, 1e-5);
    near(out[1], out[0] / 10.0, 1e-12);
    let out = solved("sea_state", &[]);
    near(out[0], 7.776_4, 1e-3);
    near(out[1], 8.343_4, 1e-3);
    // Worked out with 9.81: the difference is below a thousandth.
    let out = solved("pile_in_waves", &[]);
    near(out[0], 28_592.3, 1e-3);
    near(out[2], 21.373_f64.to_radians(), 1e-3);
    let line = solved("line_on_ground", &[]);
    near(line[0], 468_877.9, 1e-6);
    near(line[1], 223_606.8, 1e-6);
    near(line[2], 300_000.0, 1e-9);
    near(line[3], 14.706_65, 1e-5);
    // It would lift its anchor.
    let f = formula("line_on_ground").unwrap();
    assert!(f.solve(&[5e5, 1000.0, 1e5, 2e6]).is_none());
}

#[test]
fn gas_as_a_spring_and_through_a_hole() {
    let gas = [("outside", 0.1)];
    let out = solved("gas_spring", &gas);
    near(out[0], 42.0, 1e-9);
    near(out[1], 5000.0, 1e-9);
    // Worked out with 9.81 m/s2.
    near(out[2], 1.444_755 * (9.806_65_f64 / 9.81).sqrt(), 1e-5);
    near(out[3], 7975.641, 1e-6);
    let slow = solved("gas_spring", &[("outside", 0.1), ("power", 1.0)]);
    near(slow[0], 30.0, 1e-9);
    near(slow[3], 7000.0, 1e-9);
    let out = solved("room_empties", &gas);
    near(out[0], 8.390_827, 1e-6);
    near(out[1] + 0.1, 0.189_293, 1e-5);
    near(out[2], 9.679_94, 1e-5);
    // Pressed by all of its height nothing is left.
    let f = formula("gas_spring").unwrap();
    assert!(f.solve(&[1e4, 200.0, 0.5, 0.1, 1.4, 200.0]).is_none());
}
