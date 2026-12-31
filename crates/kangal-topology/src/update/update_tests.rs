// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

/// Springs in a row: the compliance `Σ a / x` with a given sum of `x` is
/// least for `x` in proportion to `√a`.
#[test]
fn the_volume_goes_where_it_is_worth_most() {
    let a = [1.0f32, 4.0, 9.0, 0.25];
    let mut x = vec![0.3f32; 4];
    for _ in 0..60 {
        let gain: Vec<f32> = a.iter().zip(&x).map(|(a, x)| a / (x * x)).collect();
        let volume = |x: &[f32]| x.iter().map(|v| f64::from(*v)).sum::<f64>();
        x = fill(&x, &gain, &[1.0; 4], volume, 1.3, 0.1);
    }
    for (x, a) in x.iter().zip(a) {
        assert!((x - 0.2 * a.sqrt()).abs() < 1e-3, "{x}");
    }
}

/// Svanberg's cantilever of five hollow boxes (1987): the published weight
/// is 1.340 with sides 6.016, 5.309, 4.494, 3.502 and 2.153.
#[test]
fn the_cantilever_of_five_boxes() {
    // Sides from 1 to 10 as numbers from 0 to 1.
    let side = |x: f32| 1.0 + 9.0 * f64::from(x);
    let weights = [61.0, 37.0, 19.0, 7.0, 1.0];
    let mut x = vec![(4.0f32) / 9.0; 5];
    let mut moving = Moving::new(&x);
    for _ in 0..40 {
        let goal = Slopes {
            value: 0.0624 * x.iter().map(|x| side(*x)).sum::<f64>(),
            by: vec![(0.0624 * 9.0) as f32; 5],
        };
        let terms = x.iter().zip(weights);
        let limit = Slopes {
            value: terms
                .clone()
                .map(|(x, w)| w / side(*x).powi(3))
                .sum::<f64>()
                - 1.0,
            by: terms
                .map(|(x, w)| (-27.0 * w / side(*x).powi(4)) as f32)
                .collect(),
        };
        x = moving.next(&x, &goal, &[limit], 0.3);
    }
    let weight = 0.0624 * x.iter().map(|x| side(*x)).sum::<f64>();
    assert!((weight - 1.340).abs() < 5e-4, "{weight}");
    for (x, want) in x.iter().zip([6.016, 5.309, 4.494, 3.502, 2.153]) {
        assert!((side(*x) - want).abs() < 0.01, "{} for {want}", side(*x));
    }
}

/// Two limits, only one of which counts at the end: the least of `x + y`
/// with `x y ≥ 0.09` and `x ≥ 0.45`.
#[test]
fn several_limits() {
    let mut x = vec![0.9f32, 0.9];
    let mut moving = Moving::new(&x);
    for _ in 0..50 {
        let (a, b) = (f64::from(x[0]), f64::from(x[1]));
        let goal = Slopes {
            value: a + b,
            by: vec![1.0, 1.0],
        };
        let product = Slopes {
            value: 0.09 / (a * b) - 1.0,
            by: vec![(-0.09 / (a * a * b)) as f32, (-0.09 / (a * b * b)) as f32],
        };
        let least = Slopes {
            value: 0.45 - a,
            by: vec![-1.0, 0.0],
        };
        x = moving.next(&x, &goal, &[product, least], 0.2);
    }
    assert!(
        (x[0] - 0.45).abs() < 1e-3 && (x[1] - 0.2).abs() < 1e-3,
        "{x:?}"
    );
}
