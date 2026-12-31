// SPDX-License-Identifier: AGPL-3.0-or-later
//! The small steps of the response cases.

use super::*;

#[test]
fn a_swing_is_farthest_out_where_it_is_longest() {
    // A flat ellipse, turned: half axes 5 and 1.
    let (long, short) = (DVec3::new(3.0, 4.0, 0.0), DVec3::new(-0.8, 0.6, 0.0));
    let (s, c) = 0.7_f64.sin_cos();
    let (re, im) = (long * c - short * s, long * s + short * c);
    let own = Swing {
        re: re.to_array().to_vec(),
        im: im.to_array().to_vec(),
    };
    let far = farthest(&own, 0);
    assert!((far.length() - 5.0).abs() < 1e-12, "{far}");
    assert!((own.largest(Form::Length)[0] - 5.0).abs() < 1e-12);
}

#[test]
fn a_long_chart_keeps_its_peak() {
    let point = |i: usize| [i as f64, if i == 4321 { 9.0 } else { 1.0 }];
    let kept = thinned((0..10_000).map(point).collect());
    assert!(kept.len() <= CHART);
    assert!(kept.contains(&[4321.0, 9.0]));
}

#[test]
fn a_table_over_time_says_how_fast_it_is() {
    let table = |points: &[[f64; 2]]| Curve::new(points.to_vec(), Interpolation::Linear).unwrap();
    // Up in 5 ms: as fast as a swing of 50 Hz.
    let rise = table(&[[0.0, 0.0], [0.005, 1.0], [0.1, 1.0]]);
    assert!((highest_of(&rise, 0.2) - 50.0).abs() < 1e-9);
    // Many points of one rise are one rise; the fall is a jump.
    let steps = (0..=20).map(|i| [0.001 * f64::from(i), f64::from(i * i)]);
    let many: Vec<[f64; 2]> = steps.chain([[0.02, 0.0]]).collect();
    assert!((highest_of(&table(&many), 0.5) - 12.5).abs() < 1e-9);
    // Always the same: only as fast as the study is long.
    assert!((highest_of(&Curve::constant(1.0), 0.5) - 0.5).abs() < 1e-12);
}
