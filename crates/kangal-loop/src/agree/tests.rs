// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loops with a known answer: a straight law, twenty numbers that pull at each
//! other, a wire whose resistance grows with its warmth, plates on a spring.

use super::*;

/// Most rounds of a test.
const MANY: usize = 400;

/// Runs `g` from `start`: the end, the rounds and the values.
fn run(
    g: impl Fn(&[f64]) -> Vec<f64>,
    start: Vec<f64>,
    way: Way,
    limit: f64,
) -> (Verdict, Agreement) {
    let wire = Wire {
        limit,
        zero: 0.0,
        least: 0.0,
        lowest: f64::NEG_INFINITY,
    };
    let mut a = Agreement::new(vec![wire], way, vec![start]);
    for _ in 0..MANY {
        let given = g(&a.values()[0]);
        let end = a.round(vec![given]);
        if end != Verdict::Again {
            return (end, a);
        }
    }
    (Verdict::Again, a)
}

fn straight(a: f64) -> impl Fn(&[f64]) -> Vec<f64> {
    move |x| vec![-a * x[0] + 1.0 + a]
}

const LIMIT: f64 = 1e-6;

#[test]
fn a_straight_law_takes_the_rounds_its_rate_says() {
    let of = |a: f64, way| {
        let (end, own) = run(straight(a), vec![0.0], way, LIMIT);
        (end, own.rounds())
    };
    assert_eq!(of(0.5, Way::AsItIs), (Verdict::Met, 22));
    assert_eq!(of(0.5, Way::Part(0.5)), (Verdict::Met, 12));
    assert_eq!(of(0.5, Way::Part(1.0 / 1.5)), (Verdict::Met, 2));
    for a in [0.5, 1.5, 3.0] {
        for way in [Way::Aitken(0.5), Way::Rounds(0.5), Way::Found] {
            let (end, own) = run(straight(a), vec![0.0], way, LIMIT);
            assert_eq!((end, own.rounds()), (Verdict::Met, 3), "{a} {way:?}");
            assert!((own.values()[0][0] - 1.0).abs() < 1e-9);
        }
    }
}

#[test]
fn a_swing_is_never_taken_for_the_answer() {
    let (end, _) = run(straight(1.5), vec![0.0], Way::AsItIs, LIMIT);
    assert_eq!(end, Verdict::Away(0));
    // 0, 2, 0, 2 for ever.
    let (end, own) = run(straight(3.0), vec![0.0], Way::Part(0.5), LIMIT);
    assert_eq!((end, own.rounds()), (Verdict::Circles, 3));
}

/// Judged by the step such a loop would end at 0.8 after 402 rounds.
#[test]
fn a_small_part_is_not_a_small_difference() {
    let (end, own) = run(straight(3.0), vec![0.0], Way::Part(0.001), 1e-3);
    assert_eq!(end, Verdict::Again);
    assert!(own.moved()[0] > 0.5, "{:?}", own.moved());
}

/// Twenty numbers whose changes have the values -4, -2, 0.9 and 17 between
/// -0.3 and 0.3, turned by reflections so that all pull at all.
#[test]
fn twenty_numbers_agree_from_the_rounds_before() {
    const N: usize = 20;
    let mut rates = vec![-4.0, -2.0, 0.9];
    rates.extend((0..17).map(|i| -0.3 + 0.6 * f64::from(i) / 16.0));
    // Two reflections, each its own inverse.
    let mirrors: Vec<Vec<f64>> = [0.7, 1.9]
        .iter()
        .map(|s| {
            let v: Vec<f64> = (0..N).map(|i| (s * (i as f64 + 1.0)).sin()).collect();
            let length = v.iter().map(|v| v * v).sum::<f64>().sqrt();
            v.into_iter().map(|v| v / length).collect()
        })
        .collect();
    let mirrored = |x: &[f64], m: &[f64]| -> Vec<f64> {
        let along: f64 = x.iter().zip(m).map(|(a, b)| a * b).sum();
        x.iter().zip(m).map(|(a, b)| a - 2.0 * along * b).collect()
    };
    let answer: Vec<f64> = (0..N).map(|i| 1.0 + 0.1 * i as f64).collect();
    let g = |x: &[f64]| -> Vec<f64> {
        let off: Vec<f64> = x.iter().zip(&answer).map(|(a, b)| a - b).collect();
        let seen = mirrored(&mirrored(&off, &mirrors[0]), &mirrors[1]);
        let grown: Vec<f64> = seen.iter().zip(&rates).map(|(a, r)| a * r).collect();
        let back = mirrored(&mirrored(&grown, &mirrors[1]), &mirrors[0]);
        back.iter().zip(&answer).map(|(a, b)| a + b).collect()
    };
    let start = || vec![0.0; N];
    assert_eq!(run(g, start(), Way::AsItIs, LIMIT).0, Verdict::Away(0));
    let (end, own) = run(g, start(), Way::Rounds(0.35), LIMIT);
    assert_eq!(end, Verdict::Met);
    assert!(own.rounds() <= 20, "{}", own.rounds());
    let off = own.values()[0].iter().zip(&answer);
    assert!(off.into_iter().all(|(a, b)| (a - b).abs() < 1e-4));
    // A slow part is not called settled before what is left is small too.
    let (end, own) = run(g, start(), Way::Part(0.35), LIMIT);
    assert_eq!(end, Verdict::Met);
    let off = own.values()[0].iter().zip(&answer);
    let far = off.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(far < 2e-5, "{far}");
}

/// `I² R0 (1 + a T)` against `h T`, warmer than its surroundings by T.
#[test]
fn a_wire_settles_where_its_warm_resistance_says() {
    let (grows, cooled) = (0.004, 0.5);
    let driven = |t: &[f64]| vec![40.0 * (1.0 + grows * t[0]) / cooled];
    let wanted = 40.0 / (cooled - 40.0 * grows);
    assert!((wanted - 117.647_059).abs() < 1e-6);
    for way in [Way::AsItIs, Way::Found, Way::Rounds(0.5)] {
        let (end, own) = run(driven, vec![0.0], way, 1e-9);
        assert_eq!(end, Verdict::Met, "{way:?}");
        assert!((own.values()[0][0] - wanted).abs() < 1e-5, "{way:?}");
    }
    let (_, own) = run(driven, vec![0.0], Way::AsItIs, 1e-9);
    assert!((own.rates()[0].unwrap() - 0.32).abs() < 1e-6);
    // Under a given voltage it swings and settles.
    let held = |t: &[f64]| vec![400.0 / (1.0 + grows * t[0]) / cooled];
    let wanted = (-1.0 + (1.0 + 4.0 * grows * 800.0f64).sqrt()) / (2.0 * grows);
    let (end, own) = run(held, vec![0.0], Way::AsItIs, 1e-6);
    assert_eq!(end, Verdict::Met);
    assert!((own.values()[0][0] - wanted).abs() < 1e-2);
    let (end, own) = run(held, vec![0.0], Way::Aitken(0.5), 1e-6);
    assert_eq!(end, Verdict::Met);
    assert!((own.values()[0][0] - 339.354_391).abs() < 1e-3);
    assert!(own.rounds() < 10, "{}", own.rounds());
    // With 2.5 times the heat there is no end to it.
    let away = |t: &[f64]| vec![140.0 * (1.0 + grows * t[0]) / cooled];
    let (end, own) = run(away, vec![0.0], Way::AsItIs, 1e-6);
    assert_eq!(end, Verdict::Away(0));
    assert!(own.rates()[0].unwrap() > 1.0);
}

/// `x = eps A V² / (2 k (d - x)²)`: the plates snap together at a third.
#[test]
fn plates_on_a_spring_settle_until_they_snap() {
    let (stiff, gap, area, eps) = (2.0_f64, 0.01_f64, 1.0, 8.854_187_812_8e-12);
    let snap = (8.0 * stiff * gap * gap * gap / (27.0 * eps * area)).sqrt();
    assert!((snap - 258.704_358).abs() < 1e-5);
    let of = |part: f64| {
        let volts = part * snap;
        move |x: &[f64]| {
            let left = gap - x[0];
            // Beyond the other plate there is no gap.
            let push = match left > 0.0 {
                true => eps * area * volts * volts / (2.0 * left * left),
                false => f64::NAN,
            };
            vec![push / stiff]
        }
    };
    for (part, wanted) in [(0.8, 0.123_383_434), (0.99, 0.280_418_429)] {
        let (end, own) = run(of(part), vec![0.0], Way::AsItIs, 1e-8);
        assert_eq!(end, Verdict::Met, "{part}");
        let x = own.values()[0][0] / gap;
        assert!((x - wanted).abs() < 1e-6, "{part}: {x}");
    }
    assert_eq!(
        run(of(1.01), vec![0.0], Way::AsItIs, 1e-8).0,
        Verdict::Away(0)
    );
}

#[test]
fn a_size_counts_from_the_zero_of_the_wire() {
    // 0.1 K of 10 K above a room of 293 K: one part in a hundred.
    let wire = Wire {
        limit: 1e-3,
        zero: 293.0,
        least: 1.0,
        lowest: 1.0,
    };
    let mut a = Agreement::new(vec![wire], Way::AsItIs, vec![vec![302.9; 4]]);
    assert_eq!(a.round(vec![vec![303.0; 4]]), Verdict::Again);
    assert!((a.moved()[0] - 0.01).abs() < 1e-9);
    // One that stands still has settled, also where there is no warmth at all.
    let mut a = Agreement::new(vec![wire], Way::Found, vec![vec![293.0; 4]]);
    assert_eq!(a.round(vec![vec![293.0; 4]]), Verdict::Met);
    let mut a = Agreement::new(vec![wire], Way::Found, vec![vec![293.0; 4]]);
    assert_eq!(a.round(vec![vec![293.0; 3]]), Verdict::Away(0));
}
