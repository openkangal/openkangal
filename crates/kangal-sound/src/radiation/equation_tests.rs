// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::hand::{breathing_ball, swinging_ball};
use crate::radiation::{ball, disc};
use kangal_linsolve::never;

fn unit() -> Medium {
    Medium::new(1.0, 1.0)
}

/// The frequency at which `k a = ka` for a radius of one in that medium.
fn at(ka: f64) -> f64 {
    ka / TAU
}

/// A ball of 1280 triangles whose area is that of the true one.
fn round() -> Skin {
    let first = Skin::of(&ball([0.0; 3], 1.0, 3), Around::Free).unwrap();
    let area: f64 = first.pieces.iter().map(|p| p.area).sum();
    let radius = (2.0 * TAU / area).sqrt();
    Skin::of(&ball([0.0; 3], radius, 3), Around::Free).unwrap()
}

/// Also where the space inside rings, at `ka` = pi, 4.49 and 2 pi, and where
/// the first form alone gives anything.
#[test]
fn a_ball_that_breathes_meets_its_closed_form() {
    let skin = round();
    let even = vec![c64::new(1.0, 0.0); skin.pieces.len()];
    for ka in [0.1, 1.0, std::f64::consts::PI, 4.49] {
        let p = pressures(&skin, &unit(), &[even.clone()], at(ka), &never).unwrap();
        let known = breathing_ball(ka);
        for p in &p[0] {
            assert!(
                (p - known).norm() < 0.04 * known.norm(),
                "{ka}: {p} for {known}"
            );
        }
    }
}

#[test]
fn a_ball_that_swings_meets_its_closed_form() {
    let skin = round();
    let up: Vec<c64> = (skin.pieces.iter())
        .map(|p| c64::new(p.normal[2], 0.0))
        .collect();
    let twice: Vec<c64> = up.iter().map(|v| v * 2.0).collect();
    for ka in [0.2, 1.5, 3.0] {
        let velocities = [up.clone(), twice.clone()];
        let p = pressures(&skin, &unit(), &velocities, at(ka), &never).unwrap();
        let known = swinging_ball(ka);
        for ((one, two), v) in p[0].iter().zip(&p[1]).zip(&up) {
            assert!((one - known * v.re).norm() < 0.05 * known.norm());
            assert!((one * 2.0 - two).norm() < 1e-9);
        }
    }
}

/// A piston in a wall meets on the average what `piston::flanged` says.
#[test]
fn a_piston_in_a_wall_meets_its_impedance() {
    let skin = Skin::of(&disc(1.0, 10), Around::InWall).unwrap();
    let even = vec![c64::new(1.0, 0.0); skin.pieces.len()];
    for ka in [0.3, 1.0, 3.0] {
        let p = pressures(&skin, &unit(), &[even.clone()], at(ka), &never).unwrap();
        let mut mean = c64::default();
        let mut area = 0.0;
        for (p, piece) in p[0].iter().zip(&skin.pieces) {
            mean += *p * piece.area;
            area += piece.area;
        }
        let known = crate::piston::flanged(ka);
        assert!((mean / area - known).norm() < 0.02 * known.norm());
    }
}

/// Short sums give what the full matrix gives, in the open and over a floor.
#[test]
fn short_sums_agree_with_the_full_matrix() {
    let floor = Around::Plane {
        point: [0.0, 0.0, -1.1],
        normal: [0.0, 0.0, 1.0],
        hard: true,
    };
    for around in [Around::Free, floor] {
        let skin = Skin::of(&ball([0.0; 3], 1.0, 3), around).unwrap();
        let along = |k: usize| -> Vec<c64> {
            let each = skin.pieces.iter();
            each.map(|p| c64::new(p.normal[k], 0.3)).collect()
        };
        let velocities = [along(0), along(2)];
        for ka in [0.5, std::f64::consts::PI, 5.0] {
            let of = |full| pressures_with(&skin, &unit(), &velocities, at(ka), full, &never);
            let (short, long) = (of(100).unwrap(), of(FULL).unwrap());
            for (short, long) in short.iter().zip(&long) {
                let largest = long.iter().map(|p| p.norm()).fold(0.0, f64::max);
                for (s, l) in short.iter().zip(long) {
                    assert!((s - l).norm() < 1e-3 * largest, "{ka}: {s} for {l}");
                }
            }
        }
    }
}

#[test]
fn wrong_velocities_and_a_stop_are_errors() {
    let skin = round();
    let few = vec![c64::default(); 3];
    let got = pressures(&skin, &unit(), &[few], 1.0, &never);
    assert!(matches!(got, Err(SoundError::BadValue(_))));
    let even = vec![c64::default(); skin.pieces.len()];
    let got = pressures(&skin, &unit(), &[even], 1.0, &|| true);
    assert_eq!(got.err(), Some(SoundError::Stopped));
}
