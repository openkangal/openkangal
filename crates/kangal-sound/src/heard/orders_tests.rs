// SPDX-License-Identifier: AGPL-3.0-or-later
//! A run-up from 10 to 60 turns a second in 10 s with the orders 1, 2.5 and 6
//! and a tone that does not follow the speed.

use super::*;

const RATE: f64 = 12_000.0;

fn turns(t: f64) -> f64 {
    10.0 * t + 2.5 * t * t
}

fn run_up() -> Signal {
    let at = |i: usize| {
        let t = i as f64 / RATE;
        let a = TAU * turns(t);
        a.sin()
            + 0.5 * (2.5 * a + 0.3).sin()
            + 0.2 * (6.0 * a).sin()
            + 0.3 * (TAU * 400.0 * t).sin()
    };
    Signal {
        rate: RATE,
        values: (0..120_000).map(at).collect(),
    }
}

/// When `q` turns are done.
fn moment(q: f64) -> f64 {
    2.0 * q / (10.0 + (100.0 + 10.0 * q).sqrt())
}

fn marks() -> Marks {
    Marks {
        times: (0..=350).map(|q| moment(q.into())).collect(),
        per_turn: 1.0,
    }
}

fn has_its_orders(own: &Orders) {
    assert_eq!(own.jumps, 0);
    for (order, known) in [(1.0, 1.0), (2.5, 0.5), (6.0, 0.2)] {
        for [speed, size] in own.over_speed(order) {
            assert!(
                (size / known - 1.0).abs() < 0.005,
                "{order} {speed}: {size}"
            );
        }
    }
    let mut strongest = own.strongest(3);
    strongest.sort_by(f64::total_cmp);
    assert_eq!(strongest, [1.0, 2.5, 6.0]);
}

#[test]
fn orders_keep_their_size_while_the_speed_rises() {
    let own = orders(&run_up(), &marks(), 8.0, &|| false).unwrap();
    has_its_orders(&own);
    // The mean speed of the first 32 turns.
    let known = 60.0 * 32.0 / moment(32.0);
    assert!((own.pieces[0].speed - known).abs() < 1e-3);
}

#[test]
fn a_table_of_the_speed_gives_the_same() {
    let marks = Marks::of_speed(&[[0.0, 600.0], [10.0, 3600.0]]).unwrap();
    for (i, t) in marks.times.iter().enumerate() {
        assert!((t - moment(i as f64 / 8.0)).abs() < 1e-9);
    }
    has_its_orders(&orders(&run_up(), &marks, 8.0, &|| false).unwrap());
    assert!(Marks::of_speed(&[[0.0, 600.0], [10.0, 0.0]]).is_err());
}

#[test]
fn between_the_marks_the_angle_is_a_parabola() {
    let own = marks();
    for i in 1..3500 {
        let q = 0.1 * f64::from(i);
        assert!((own.time(q, [0, 350]) - moment(q)).abs() < 1e-9, "{q}");
    }
}

#[test]
fn pulses_are_found_where_they_rise() {
    // Two pulses a turn, 25 turns a second, with noise under the threshold.
    let at = |i: usize| {
        let part = (i as f64 * 50.0 / RATE).fract();
        let noise = if i % 2 == 0 { 0.1 } else { -0.1 };
        noise
            + if (0.25..0.5).contains(&part) {
                5.0
            } else {
                0.0
            }
    };
    let channel = Signal {
        rate: RATE,
        values: (0..24_000).map(at).collect(),
    };
    let own = Marks::of_pulses(&channel, 2).unwrap();
    assert_eq!(own.times.len(), 100);
    assert!(own
        .times
        .windows(2)
        .all(|w| (w[1] - w[0] - 0.02).abs() < 1e-4));
    assert!(Marks::of_pulses(&channel, 0).is_err());
}

#[test]
fn a_jump_of_the_speed_parts_the_course() {
    let mut times: Vec<f64> = (0..100).map(|i| 0.1 * f64::from(i)).collect();
    times.extend((1..100).map(|i| 9.9 + 0.04 * f64::from(i)));
    let own = Marks {
        times,
        per_turn: 1.0,
    };
    assert_eq!(own.runs(), [[0, 99], [99, 198]]);
    let sound = run_up();
    let got = orders(&sound, &own, 8.0, &|| false).unwrap();
    assert_eq!(got.jumps, 1);
    // An order that cannot be in the recording.
    let own = orders(&sound, &marks(), 200.0, &|| false);
    assert!(own.unwrap_err().to_string().contains("order 200"));
}
