// SPDX-License-Identifier: AGPL-3.0-or-later
//! A rotor covered with a thin layer of metal in the turning field of a thin
//! winding: pull, heat and the slip of the most pull are known in closed form.

use kangal_machine::cage::{AtSlip, CageBench};
use kangal_machine::field::Field;
use kangal_machine::{Filling, Law, Outline, Plan, Region};
use std::f64::consts::{PI, TAU};

const PAIRS: usize = 20;
/// Of a pole, mm.
const POLE: f64 = 100.0;
const SLIPS: [f64; 5] = [0.0, 0.01, 0.05, 0.2, 1.0];

fn never() -> bool {
    false
}

/// The layer, `t` mm thick and as conducting as copper of 1 mm, lies on the inner
/// iron; the winding on the outer one. One of 40 parts is computed.
fn motor(voltage: f64, ring: [f64; 2]) -> (Vec<AtSlip>, f64) {
    let (t, wide) = (0.1, 0.1);
    let radius = PAIRS as f64 * POLE / PI;
    let pole = PI / PAIRS as f64;
    let iron = || Filling {
        law: Law::Straight(1e5),
        ..Filling::empty()
    };
    let region = |outline, filling| Region { outline, filling };
    let outside = radius + 1.0 + wide;
    let start = 0.25 * pole;
    let piece = |a: f64, b: f64, from: f64, way: f64, n| Outline::arc([a, b], from, way, n);
    let inner = vec![
        region(piece(radius - 40.0, radius - t, start, pole, 180), iron()),
        region(
            piece(radius - t, radius, start, pole, 180),
            Filling::empty(),
        ),
    ];
    // +A -C +B, each a third of a pole wide.
    let belts = [(0, 1.0), (2, -1.0), (1, 1.0)];
    let mut outer = vec![region(
        piece(outside, outside + 40.0, start, pole, 180),
        iron(),
    )];
    for (k, (phase, sign)) in belts.into_iter().enumerate() {
        let mut turns = [0.0; 3];
        turns[phase] = sign * 10.0;
        let from = start + pole / 3.0 * k as f64;
        outer.push(region(
            piece(outside - wide, outside, from, pole / 3.0, 60),
            Filling::wound(turns),
        ));
    }
    let field = Field::new(Plan {
        inner,
        outer,
        gap: [radius, outside - wide],
        inner_turns: true,
        sectors: 2 * PAIRS,
        opposite: true,
        start: [start; 2],
        outside: outside + 45.0,
        size: 6.0,
        off: 1e-3,
        along_gap: None,
    })
    .unwrap();
    let bench = CageBench {
        field: &field,
        pairs: PAIRS,
        regions: &[1],
        count: 2 * PAIRS,
        conductivity: 5.8e4 / t,
        long: 100.0,
        paths: 1,
        resistance: 0.1,
        ends: 0.0,
        ring,
        voltage,
        hertz: 50.0,
    };
    let all = bench.at(&SLIPS, &never).unwrap();
    (all, radius)
}

#[test]
fn a_thin_layer_is_pulled_as_the_closed_form_says() {
    let (all, radius) = motor(400.0, [0.0; 2]);
    let w = TAU * 50.0;
    let area = TAU * radius * 100.0;
    // J/mm³ for 1 A/mm of sheet, times 1e9: the layers one above the other in
    // the flat, solved for one wave.
    let known = [0.0, 3.104_583, 8.321_457, 4.035_224, 0.858_685];
    for (p, known) in all.iter().zip(known) {
        // The belts of 60 degrees make 3/pi of their strength as a wave.
        let sheet = 3.0 / PI * 10.0 * p.current / (POLE / 3.0);
        let pull = known * 1e-9 * sheet * sheet;
        // J/mm³ are 1000 N/mm²: the torque in N·m is J.
        let torque = pull * area * radius;
        let of_most = 8e-9 * sheet * sheet * area * radius;
        assert!(
            (p.torque - torque).abs() < 0.02 * torque.max(0.02 * of_most),
            "slip {}: {} {torque}",
            p.slip,
            p.torque
        );
        // What passes the gap heats the rotor by the part that slips.
        let passed = p.torque * w / PAIRS as f64;
        assert!((p.bars - p.slip * passed).abs() <= 1e-3 * passed.abs() + 1e-6);
        // And it is what the supply gives beside the heat of the winding.
        let given = p.taken - p.winding;
        assert!(
            (given - passed).abs() < 5e-3 * p.taken.abs(),
            "{given} {passed}"
        );
        assert_eq!(p.rings, 0.0);
    }
}

/// With rings the heat parts as their resistance does, and the balance holds.
#[test]
fn rings_take_their_share_of_the_heat() {
    let (all, _) = motor(400.0, [1e-5, 1e-9]);
    let w = TAU * 50.0;
    for p in all.iter().filter(|p| p.slip > 0.0) {
        let passed = p.torque * w / PAIRS as f64;
        let heat = p.bars + p.rings;
        assert!(p.rings > 0.0);
        assert!((heat / (p.slip * passed) - 1.0).abs() < 1e-3, "{}", p.slip);
        // Here two bars stand opposite: each ring carries half of a bar.
        assert!((p.ring_current / p.bar_current - 0.5).abs() < 1e-9);
    }
}
