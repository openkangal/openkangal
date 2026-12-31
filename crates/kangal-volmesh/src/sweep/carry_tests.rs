// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sections carried along ways whose places are known.

use super::*;
use std::f64::consts::{FRAC_PI_2, TAU};

const ROUND: usize = 16;

/// A circle of radius 10 in the plane z = 0.
fn ring() -> Vec<DVec3> {
    let at = |i: usize| {
        let a = TAU * i as f64 / ROUND as f64;
        10.0 * DVec3::new(a.cos(), a.sin(), 0.0)
    };
    (0..ROUND).map(at).collect()
}

/// Turned about the line x = -50 along y.
fn bent(p: DVec3, angle: f64) -> DVec3 {
    let r = p.x + 50.0;
    DVec3::new(r * angle.cos() - 50.0, p.y, -r * angle.sin())
}

/// The inside of an elbow turns with its outline, from both ends.
#[test]
fn an_elbow_is_carried_as_it_turns() {
    let layers = |k: usize| FRAC_PI_2 * k as f64 / 8.0;
    let places: Vec<Vec<DVec3>> = (0..=8)
        .map(|k| ring().into_iter().map(|p| bent(p, layers(k))).collect())
        .collect();
    let outlines: Vec<Outline> = places.iter().map(|p| Outline::new(p, &[ROUND])).collect();
    for from in [0, 8] {
        let way = Carried::new(&outlines[from], &outlines);
        for p in [
            DVec3::ZERO,
            DVec3::new(4.0, -3.0, 0.0),
            DVec3::new(-7.0, 5.0, 0.0),
        ] {
            let start = bent(p, layers(from));
            let weights = way.weights(start);
            for k in 0..=8 {
                let off = way.place(start, &weights, k).distance(bent(p, layers(k)));
                assert!(off < 1e-12, "{off} on layer {k} from {from}");
            }
        }
    }
}

/// From a circle to an ellipse and a shift: an even map, met exactly.
#[test]
fn an_even_change_of_the_outline_goes_inside() {
    let map = |p: DVec3| DVec3::new(1.5 * p.x + 0.2 * p.y + 3.0, 0.8 * p.y - 1.0, p.z + 40.0);
    let to: Vec<DVec3> = ring().into_iter().map(map).collect();
    let outlines = [Outline::new(&ring(), &[ROUND]), Outline::new(&to, &[ROUND])];
    let way = Carried::new(&outlines[0], &outlines);
    let p = DVec3::new(2.0, 6.0, 0.0);
    let there = way.place(p, &way.weights(p), 1);
    assert!(there.distance(map(p)) < 1e-12, "{there}");
}

/// What an even map does not reach is spread: near a point of the outline its
/// own share counts almost alone.
#[test]
fn the_rest_is_spread_from_the_outline() {
    let mut to = ring();
    to[0].x += 1.0;
    let outlines = [Outline::new(&ring(), &[ROUND]), Outline::new(&to, &[ROUND])];
    let way = Carried::new(&outlines[0], &outlines);
    let p = DVec3::new(10.0 - 1e-4, 0.0, 0.0);
    let there = way.place(p, &way.weights(p), 1);
    assert!((there.x - 11.0).abs() < 1e-3, "{there}");
}
