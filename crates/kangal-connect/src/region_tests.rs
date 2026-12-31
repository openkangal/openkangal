// SPDX-License-Identifier: AGPL-3.0-or-later
//! Common areas against closed forms.

use super::*;
use std::f64::consts::{PI, TAU};

fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<DVec2> {
    [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
        .map(|(a, b)| DVec2::new(x + a, y + b))
        .to_vec()
}

fn disc(x: f64, y: f64, r: f64, n: usize) -> Vec<DVec2> {
    // Of the disc's area, as the faces are sampled.
    let step = TAU / n as f64;
    let r = r * (step / step.sin()).sqrt();
    (0..n)
        .map(|k| DVec2::new(x, y) + DVec2::from_angle(k as f64 * step) * r)
        .collect()
}

fn hole(mut l: Vec<DVec2>) -> Vec<DVec2> {
    l.reverse();
    l
}

#[test]
fn rectangles_with_their_centre() {
    let a = Region::new(&[rect(0.0, 0.0, 100.0, 60.0)]);
    let b = Region::new(&[rect(80.0, 10.0, 40.0, 30.0)]);
    for c in [a.common(&b), b.common(&a)] {
        assert!((c.area - 600.0).abs() < 1e-9, "{c:?}");
        assert!(c.centre.distance(DVec2::new(90.0, 25.0)) < 1e-9, "{c:?}");
    }
    // Side by side, corner to corner and apart.
    for (x, y) in [(100.0, 0.0), (100.0, 60.0), (200.0, 0.0)] {
        let o = Region::new(&[rect(x, y, 10.0, 10.0)]);
        assert_eq!(a.common(&o), Common::default());
    }
    // On itself, and run the other way round.
    let turned = Region::new(&[hole(rect(0.0, 0.0, 100.0, 60.0))]);
    assert!((a.common(&turned).area - 6000.0).abs() < 1e-8);
    assert!((a.moved(DVec2::new(50.0, 0.0)).common(&a).area - 3000.0).abs() < 1e-8);
}

#[test]
fn slanted_sides() {
    // A diamond of half diagonal 1 and the square 0..1: a triangle of 1/2.
    let diamond = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)]
        .map(|(x, y)| DVec2::new(x, y))
        .to_vec();
    let c = Region::new(&[diamond]).common(&Region::new(&[rect(0.0, 0.0, 1.0, 1.0)]));
    assert!((c.area - 0.5).abs() < 1e-12, "{c:?}");
    assert!(c.centre.distance(DVec2::splat(1.0 / 3.0)) < 1e-12, "{c:?}");
}

#[test]
fn a_head_over_a_hole_is_a_ring() {
    let plate = Region::new(&[
        rect(-30.0, -20.0, 60.0, 40.0),
        hole(disc(3.0, 2.0, 5.5, 256)),
    ]);
    let head = Region::new(&[disc(3.0, 2.0, 8.0, 200)]);
    let c = plate.common(&head);
    assert!((c.area - PI * (64.0 - 30.25)).abs() < 1e-9, "{c:?}");
    assert!(c.centre.distance(DVec2::new(3.0, 2.0)) < 1e-9, "{c:?}");
}

#[test]
fn two_discs_share_a_lens() {
    // Radius 1, centres 1 apart: 2π/3 - √3/2.
    let a = Region::new(&[disc(0.0, 0.0, 1.0, 256)]);
    let b = Region::new(&[disc(1.0, 0.0, 1.0, 256)]);
    let c = a.common(&b);
    let want = TAU / 3.0 - 3f64.sqrt() / 2.0;
    assert!((c.area - want).abs() < 2e-4, "{} {want}", c.area);
    assert!(c.centre.distance(DVec2::new(0.5, 0.0)) < 1e-3);
}
