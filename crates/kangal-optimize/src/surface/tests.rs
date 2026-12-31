// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::front::{hypervolume, unbeaten};
use crate::normal::{below, expected_gain};
use crate::random::Random;
use crate::sampling::spread;
use crate::surface::{chance, Column, Surface};

fn plain(values: &[f64]) -> Column<'_> {
    Column {
        values,
        slopes: &[],
    }
}

#[test]
fn the_surface_goes_through_its_points_and_is_sure_there() {
    let mut random = Random::new(3);
    let points = spread(20, 2, &[], &mut random);
    let f = |p: &[f64]| (3.0 * p[0]).sin() + p[1] * p[1];
    let values: Vec<f64> = points.iter().map(|p| f(p)).collect();
    let s = Surface::new(&points, plain(&values), None);
    for (p, v) in points.iter().zip(&values) {
        assert!((s.value(p) - v).abs() < 1e-4);
        assert!(s.at(p).1 < 1e-3);
    }
    let mut off: Vec<f64> = (0..200)
        .map(|_| [random.part(), random.part()])
        .map(|p| (s.value(&p) - f(&p)).abs())
        .collect();
    off.sort_by(f64::total_cmp);
    // A separate program with the same kernel, on six other sets of 20
    // points: 0.0016 at most in the middle of the list, 0.0098 at nine tenths.
    println!("off by {}, {}, {}", off[100], off[180], off[199]);
    assert!(off[100] < 0.0025 && off[180] < 0.015);
    assert!(s.at(&[0.5, 0.5]).1 < s.at(&[3.0, 3.0]).1);
}

/// Bending stress over the height: a hundredfold range.
#[test]
fn values_over_decades_are_fitted_by_their_logarithm() {
    let points: Vec<Vec<f64>> = (0..8).map(|n| vec![n as f64 / 7.0]).collect();
    let f = |x: f64| 5.0 / (0.1 + 0.9 * x).powi(2);
    let values: Vec<f64> = points.iter().map(|p| f(p[0])).collect();
    let s = Surface::new(&points, plain(&values), None);
    // How far a separate program with the same kernel is off, with the most
    // likely length: 0.0754 where the curve is steepest.
    for (x, want) in [
        (0.07, 0.0754),
        (0.3, 0.0039),
        (0.52, -0.0029),
        (0.93, -0.0024),
    ] {
        let off = s.value(&[x]) / f(x) - 1.0;
        assert!((off - want).abs() < 0.003, "{x}: {off} for {want}");
    }
}

#[test]
fn the_normal_distribution() {
    assert!((below(1.0) - 0.841_344_746).abs() < 1e-7);
    assert!((below(-2.0) - 0.022_750_132).abs() < 1e-7);
    assert!((expected_gain(0.0, 0.0, 1.0) - 0.398_942_28).abs() < 1e-7);
    assert_eq!(expected_gain(2.0, 1.5, 0.0), 0.5);
}

#[test]
fn a_failed_point_casts_doubt_around_it() {
    let good = [vec![0.5, 0.5]];
    let failed = [vec![0.9, 0.5]];
    assert!(chance(&[0.9, 0.5], &good, &failed) < 1e-9);
    assert!(chance(&[0.52, 0.5], &good, &failed) > 0.95);
}

#[test]
fn the_front_and_its_area() {
    let costs = [[1.0, 3.0], [2.0, 2.0], [3.0, 2.5], [2.5, 1.0], [1.0, 4.0]];
    assert_eq!(unbeaten(&costs), [0, 1, 3]);
    assert!((hypervolume(&costs, [4.0, 4.0]) - (3.0 + 2.0 + 1.5)).abs() < 1e-12);
}

#[test]
fn slopes_bend_the_surface() {
    let mut random = Random::new(5);
    let points = spread(8, 2, &[], &mut random);
    let f = |p: &[f64]| (3.0 * p[0]).sin() + p[1] * p[1];
    let values: Vec<f64> = points.iter().map(|p| f(p)).collect();
    let slope = |p: &Vec<f64>| Some(vec![3.0 * (3.0 * p[0]).cos(), 2.0 * p[1]]);
    let slopes: Vec<Option<Vec<f64>>> = points.iter().map(slope).collect();
    let places: Vec<[f64; 2]> = (0..200).map(|_| [random.part(), random.part()]).collect();
    let off = |of: Column| {
        let s = Surface::new(&points, of, None);
        for (p, v) in points.iter().zip(&values) {
            assert!((s.value(p) - v).abs() < 1e-3);
        }
        let each = places.iter().map(|p| (s.value(p) - f(p)).abs());
        each.sum::<f64>() / places.len() as f64
    };
    let without = off(plain(&values));
    let with = off(Column {
        values: &values,
        slopes: &slopes,
    });
    // A separate program, six sets of points: 0.022 to 0.12 without, 0.001 to
    // 0.0016 with them.
    println!("off by {without}, with slopes {with}");
    assert!(with < 0.2 * without && with < 0.005);
}

/// Of 9 points without two: the closed way against a surface of the other
/// seven with the same lengths.
#[test]
fn points_left_out_are_foretold_without_fitting_again() {
    let mut random = Random::new(8);
    let points = spread(9, 2, &[], &mut random);
    let f = |p: &[f64]| (3.0 * p[0]).sin() + p[1] * p[1];
    let values: Vec<f64> = points.iter().map(|p| f(p)).collect();
    let s = Surface::new(&points, plain(&values), None);
    let own: Vec<f64> = values.iter().map(|v| s.inwards(*v)).collect();
    let q = s.leaving();
    let left = |r: usize| -> f64 { (0..9).map(|c| q[r * 9 + c] * own[c]).sum() };
    let (a, b, c) = (q[0], q[1], q[10]);
    let whole = a * c - b * b;
    let off = [
        (c * left(0) - b * left(1)) / whole,
        (a * left(1) - b * left(0)) / whole,
    ];
    let others = super::Sites {
        points: points[2..].to_vec(),
        sloped: Vec::new(),
        along: vec![0, 1],
    };
    let anew = super::fit(&others, &own[2..], &s.form, super::NUGGET).unwrap();
    for (n, off) in off.into_iter().enumerate() {
        let k = others.beside(&s.form.rates, &points[n]);
        let told = anew.mean + super::dot(&k, &anew.weights);
        assert!((own[n] - off - told).abs() < 1e-5, "{told}");
    }
}
