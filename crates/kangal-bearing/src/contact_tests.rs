// SPDX-License-Identifier: AGPL-3.0-or-later
//! Contacts against the closed form for balls and against Table 3.2 of
//! NASA TM-81691 (Hamrock and Dowson, Ball Bearing Mechanics, 1981).

use super::*;

fn near(got: f64, want: f64, within: f64) {
    assert!((got / want - 1.0).abs() < within, "{got} for {want}");
}

/// As in the table: the effective modulus there is 228 GPa.
const TABLE: Solid = Solid {
    young: 228_000.0 * 0.91,
    ..STEEL
};
/// N.
const LOAD: f64 = 4.45;
/// The radius of the ball, mm.
const BALL: f64 = 6.35;

#[test]
fn a_ball_on_a_plate_is_the_closed_form() {
    let c = Contact::point(&TABLE, &TABLE, 1.0 / BALL, 1.0 / BALL * (1.0 + 1e-7));
    let give = 2.0 * TABLE.gives();
    let round = (0.75 * LOAD * BALL * give).cbrt();
    near(c.approach(LOAD), round * round / BALL, 1e-4);
    near(c.pressure(LOAD), 1.5 * LOAD / (PI * round * round), 1e-4);
    near(c.pressure(LOAD), 657.0, 0.01);
    // The approach in the table, 4.87e-4, is that of the report's fitted
    // formulas. For a round contact they have 1.0339, 1.5971 and 1.5277 for
    // the ratio of the sides and the two integrals instead of 1 and twice
    // pi/2, which makes it 5 % too small. The closed form above is the truth.
    let of = |ratio: f64, second: f64, first: f64| {
        let push = LOAD / (PI * ratio * 228_000.0);
        first * (9.0 / (2.0 * second * 0.5 * BALL) * push * push).cbrt()
    };
    near(of(1.0339, 1.5971, 1.5277), 4.87e-4, 0.005);
    near(c.approach(LOAD), of(1.0, PI / 2.0, PI / 2.0), 1e-4);
}

/// The outer groove of a 209 bearing: radii of 38.9 and 6.60 mm around it.
#[test]
fn a_ball_in_its_groove_is_that_of_the_table() {
    let (flat, steep) = (1.0 / BALL - 1.0 / 6.60, 1.0 / BALL - 1.0 / 38.9);
    let c = Contact::point(&TABLE, &TABLE, flat, steep);
    near(c.approach(LOAD), 2.56e-4, 0.005);
    near(c.pressure(LOAD), 256.0, 0.005);
    let e = Ellipse::of(flat, steep);
    near(1.0 / e.slender, 0.247 / 0.0336, 0.01);
    assert!((c.force(c.approach(LOAD)) - LOAD).abs() < 1e-9);
    near(c.force_of(256.0), LOAD, 0.02);
}

/// NASA TM-2012-217115, equation 28: 0.1647 E' l^(8/9) for the two contacts
/// of a roller one behind the other.
#[test]
fn a_roller_is_as_stiff_as_in_the_report() {
    let steel = Solid {
        young: 205_900.0,
        ..STEEL
    };
    let one = Contact::line(&steel, &steel, 0.1, 11.05);
    let both = one.stiffness / 2.0_f64.powf(one.exponent);
    near(both, 3.153e5, 0.005);
}

/// The width of a line contact under its pressure carries the load.
#[test]
fn the_pressure_of_a_line_adds_up_to_the_load() {
    let (steep, length, load) = (0.2, 10.0, 5000.0);
    let c = Contact::line(&STEEL, &STEEL, steep, length);
    let most = c.pressure(load);
    // Half the width, from the curvature and the pressure.
    let half = 2.0 * most * 2.0 * STEEL.gives() / steep;
    near(0.5 * PI * most * half * length, load, 1e-9);
}

/// A roller of 10 mm under 5000 N in slices of its own, by a script: even, it is
/// the whole line; tilted by a thousandth, one end carries most.
#[test]
fn a_line_in_slices_carries_what_the_whole_does() {
    let even = Contact::line(&STEEL, &STEEL, 0.2, 10.0);
    let lying = |tilt: f64, crown: f64| Contact {
        profile: Some(Profile {
            length: 10.0,
            tilt,
            crown,
        }),
        ..even
    };
    let near = |got: f64, want: f64, within: f64| {
        assert!((got / want - 1.0).abs() < within, "{got} for {want}");
    };
    near(even.approach(5000.0), 0.01300609, 1e-6);
    let flat = lying(0.0, 0.0);
    near(flat.approach(5000.0), even.approach(5000.0), 1e-9);
    near(flat.force(0.013), even.force(0.013), 1e-9);
    near(flat.pressure(5000.0), even.pressure(5000.0), 1e-9);
    near(flat.tires_as(5000.0), 5000.0, 1e-9);
    let tilted = lying(1e-3, 0.0);
    near(tilted.approach(5000.0), 0.012970, 1e-4);
    near(tilted.moment(5000.0), 3551.7, 1e-3);
    // 711.7 N/mm at the end in place of 500, and the pressure with its root.
    let more = tilted.pressure(5000.0) / even.pressure(5000.0);
    near(more, (711.7_f64 / 500.0).sqrt(), 1e-3);
    assert!(tilted.tires_as(5000.0) > 5100.0);
    // Thinner ends spare the edge.
    let crowned = lying(1e-3, 0.004);
    assert!(crowned.force(0.013) < tilted.force(0.013));
    // The slope is that of the force.
    let (x, d) = (0.012, 1e-7);
    let slope = (crowned.force(x + d) - crowned.force(x - d)) / (2.0 * d);
    near(crowned.slope(x), slope, 1e-6);
    let work = (crowned.energy(x + d) - crowned.energy(x - d)) / (2.0 * d);
    near(work, crowned.force(x), 1e-6);
}
