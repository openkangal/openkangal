// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of the model of roughness (`roughness.rs`): critical bands, the
//! way to the inner ear, the threshold in quiet and what each place makes of
//! the beats. Straight between their points.

/// Hz at 0, 0.5 ... 24.5 Bark.
const FREQUENCIES: [f64; 50] = [
    0.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 510.0, 570.0, 630.0, 700.0,
    770.0, 840.0, 920.0, 1000.0, 1080.0, 1170.0, 1270.0, 1370.0, 1480.0, 1600.0, 1720.0, 1850.0,
    2000.0, 2150.0, 2320.0, 2500.0, 2700.0, 2900.0, 3150.0, 3400.0, 3700.0, 4000.0, 4400.0, 4800.0,
    5300.0, 5800.0, 6400.0, 7000.0, 7700.0, 8500.0, 9500.0, 10_500.0, 12_000.0, 13_500.0, 15_500.0,
    20_000.0,
];

type Points = &'static [[f64; 2]];

/// Bark, dB.
#[rustfmt::skip]
const TO_INNER_EAR: Points = &[
    [0.0, 0.0], [10.0, 0.0], [12.0, 1.15], [13.0, 2.31], [14.0, 3.85], [15.0, 5.62],
    [16.0, 6.92], [16.5, 7.38], [17.0, 6.92], [18.0, 4.23], [18.5, 2.31], [19.0, 0.0],
    [20.0, -1.43], [21.0, -2.59], [21.5, -3.57], [22.0, -5.19], [22.5, -7.41], [23.0, -11.3],
    [23.5, -20.0], [24.0, -40.0], [25.0, -130.0], [26.0, -999.0],
];

/// Bark, dB.
#[rustfmt::skip]
const QUIET: Points = &[
    [0.0, 130.0], [0.01, 70.0], [0.17, 60.0], [0.8, 30.0], [1.0, 25.0], [1.5, 20.0],
    [2.0, 15.0], [3.3, 10.0], [4.0, 8.1], [5.0, 6.3], [6.0, 5.0], [8.0, 3.5], [10.0, 2.5],
    [12.0, 1.7], [13.3, 0.0], [15.0, -2.5], [16.0, -4.0], [17.0, -3.7], [18.0, -1.5],
    [19.0, 1.4], [20.0, 3.8], [21.0, 5.0], [22.0, 7.5], [23.0, 15.0], [24.0, 48.0],
    [24.5, 60.0], [25.0, 130.0],
];

/// At 0, 1 ... 24 Bark.
const WEIGHTS: [f64; 25] = [
    0.15, 0.26, 0.38, 0.47, 0.54, 0.65, 0.76, 0.83, 0.90, 0.98, 0.98, 0.90, 0.80, 0.70, 0.62, 0.54,
    0.49, 0.43, 0.39, 0.35, 0.30, 0.30, 0.30, 0.30, 0.30,
];

/// For the places from the first number on (from 0): beats a second and their
/// weight. In the first none count from 358 a second on, in the others from
/// 502 on.
#[rustfmt::skip]
const BEATS: [(usize, f64, Points); 5] = [
    (0, 358.0, &[
        [0.0, 0.0], [17.0, 0.8], [23.0, 0.95], [25.0, 0.975], [32.0, 1.0], [37.0, 0.975],
        [48.0, 0.9], [67.0, 0.8], [90.0, 0.7], [114.0, 0.6], [171.0, 0.4], [206.0, 0.3],
        [247.0, 0.2], [294.0, 0.1], [358.0, 0.0],
    ]),
    (4, 502.0, &[
        [0.0, 0.0], [32.0, 0.8], [43.0, 0.95], [56.0, 1.0], [69.0, 0.975], [92.0, 0.9],
        [120.0, 0.8], [142.0, 0.7], [165.0, 0.6], [231.0, 0.4], [277.0, 0.3], [331.0, 0.2],
        [397.0, 0.1], [502.0, 0.0],
    ]),
    (15, 502.0, &[
        [0.0, 0.0], [23.5, 0.4], [34.0, 0.6], [47.0, 0.8], [56.0, 0.9], [63.0, 0.95],
        [79.0, 1.0], [100.0, 0.975], [115.0, 0.95], [135.0, 0.9], [159.0, 0.85], [172.0, 0.8],
        [194.0, 0.7], [215.0, 0.6], [244.0, 0.5], [290.0, 0.4], [348.0, 0.3], [415.0, 0.2],
        [500.0, 0.1], [645.0, 0.0],
    ]),
    (20, 502.0, &[
        [0.0, 0.0], [19.0, 0.4], [44.0, 0.8], [52.5, 0.9], [58.0, 0.95], [75.0, 1.0],
        [101.5, 0.95], [114.5, 0.9], [132.5, 0.85], [143.5, 0.8], [165.5, 0.7], [197.5, 0.6],
        [241.0, 0.5], [290.0, 0.4], [348.0, 0.3], [415.0, 0.2], [500.0, 0.1], [645.0, 0.0],
    ]),
    (41, 502.0, &[
        [0.0, 0.0], [15.0, 0.4], [41.0, 0.8], [49.0, 0.9], [53.0, 0.965], [64.0, 0.99],
        [71.0, 1.0], [88.0, 0.95], [94.0, 0.9], [106.0, 0.85], [115.0, 0.8], [137.0, 0.7],
        [180.0, 0.6], [238.0, 0.5], [290.0, 0.4], [348.0, 0.3], [415.0, 0.2], [500.0, 0.1],
        [645.0, 0.0],
    ]),
];

/// The highest beats any place takes, a second.
pub(super) const FASTEST_BEATS: f64 = 502.0;

fn read(points: &[[f64; 2]], x: f64) -> f64 {
    let next = points.partition_point(|p| p[0] <= x);
    let (Some(a), Some(b)) = (points.get(next.wrapping_sub(1)), points.get(next)) else {
        let end = if next == 0 {
            points.first()
        } else {
            points.last()
        };
        return end.map_or(0.0, |p| p[1]);
    };
    a[1] + (x - a[0]) / (b[0] - a[0]) * (b[1] - a[1])
}

/// The place of `frequency`, Bark.
pub(super) fn bark(frequency: f64) -> f64 {
    let next = FREQUENCIES.partition_point(|f| *f <= frequency);
    if next == 0 || next == FREQUENCIES.len() {
        return if next == 0 { 0.0 } else { 24.5 };
    }
    let (a, b) = (FREQUENCIES[next - 1], FREQUENCIES[next]);
    0.5 * ((next - 1) as f64 + (frequency - a) / (b - a))
}

/// dB.
pub(super) fn to_inner_ear(bark: f64) -> f64 {
    read(TO_INNER_EAR, bark)
}

/// dB.
pub(super) fn quiet(bark: f64) -> f64 {
    read(QUIET, bark)
}

pub(super) fn weight(bark: f64) -> f64 {
    let low = (bark.max(0.0) as usize).min(WEIGHTS.len() - 1);
    let high = (low + 1).min(WEIGHTS.len() - 1);
    WEIGHTS[low] + (bark - low as f64).clamp(0.0, 1.0) * (WEIGHTS[high] - WEIGHTS[low])
}

/// What place `place`, from 0, makes of so many beats a second.
pub(super) fn beats(place: usize, beats: f64) -> f64 {
    let own = BEATS.iter().rev().find(|b| b.0 <= place);
    own.map_or(0.0, |(_, end, points)| match beats < *end {
        true => read(points, beats),
        false => 0.0,
    })
}
