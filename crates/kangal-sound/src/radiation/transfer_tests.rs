// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::radiation::{ball, Around};
use kangal_linsolve::never;

#[test]
fn a_few_solutions_give_every_frequency() {
    let skin = Skin::of(&ball([0.0; 3], 1.0, 1), Around::Free).unwrap();
    let medium = Medium::new(1.0, 1.0);
    let even = vec![1.0; skin.pieces.len()];
    let up: Vec<f64> = skin.pieces.iter().map(|p| p.normal[2]).collect();
    let patterns = [even, up];
    let point = [1.0, 0.5, 4.0];
    let range = [0.05, 0.4];
    let all = Transfer::of(&skin, &medium, &patterns, &[point], range, &never).unwrap();
    assert!(all.solutions() < 12 && all.doubt < 1e-3, "{}", all.doubt);
    for frequency in [0.05, 0.123, 0.31, 0.4] {
        let weights = vec![c64::new(0.7, 0.1), c64::new(0.0, -0.4)];
        let by = c64::new(0.0, TAU * frequency);
        let velocity: Vec<c64> = (0..skin.pieces.len())
            .map(|i| by * (weights[0] * patterns[0][i] + weights[1] * patterns[1][i]))
            .collect();
        let known = Radiator::of(&skin, medium, velocity, frequency, &never).unwrap();
        let swing = Swing { frequency, weights };
        let power = all.power(&swing).unwrap();
        assert!((power / known.power() - 1.0).abs() < 1e-3);
        let (got, known) = (all.at(&swing).unwrap()[0], known.at(&[point])[0]);
        assert!((got - known).norm() < 2e-3 * known.norm());
    }
    let outside = Swing {
        frequency: 0.5,
        weights: vec![c64::default(); 2],
    };
    assert!(all.power(&outside).is_err());
    let few = Swing {
        frequency: 0.2,
        weights: Vec::new(),
    };
    assert!(all.at(&few).is_err());
}

#[test]
fn one_frequency_is_one_solution() {
    let skin = Skin::of(&ball([0.0; 3], 1.0, 0), Around::Free).unwrap();
    let medium = Medium::new(1.0, 1.0);
    let even = vec![vec![1.0; skin.pieces.len()]];
    let one = Transfer::of(&skin, &medium, &even, &[], [0.1, 0.1], &never).unwrap();
    assert_eq!((one.solutions(), one.doubt), (1, 0.0));
}
