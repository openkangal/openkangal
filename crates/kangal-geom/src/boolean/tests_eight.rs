// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flat face that touches the hole of a ring from inside: the cut is a figure
//! eight, two loops that each begin and end where the face touches
//! (docs/design/booleans.md §20).

use super::marched_tests::identities;
use super::tests::{at, bx};
use super::{intersect, subtract};
use crate::measure::solid_properties;
use crate::primitive::make_torus;
use std::f64::consts::PI;

/// The part of the ring R 6, r 2 beyond x = 4: level by level the ring is two
/// circles 6 ± w, w = sqrt(4 - z²), and a circle of radius q has
/// q² acos(4/q) - 4 sqrt(q² - 16) beyond the line.
fn beyond() -> f64 {
    let cap = |q: f64| {
        if q <= 4.0 {
            return 0.0;
        }
        q * q * (4.0 / q).acos() - 4.0 * (q * q - 16.0).sqrt()
    };
    let n = 100_000;
    let step = PI / f64::from(n);
    (0..n)
        .map(|k| {
            let w = 2.0 * ((f64::from(k) + 0.5) * step).sin();
            (cap(6.0 + w) - cap(6.0 - w)) * w * step
        })
        .sum()
}

#[test]
fn a_block_whose_side_touches_the_hole_of_a_ring() {
    let ring = make_torus(&at(0.0, 0.0, 0.0), 6.0, 2.0).unwrap();
    let block = bx([4.0, -10.0, -10.0], [30.0, 20.0, 20.0]);
    let (whole, part) = (48.0 * PI * PI, beyond());
    assert!((part - 124.6156).abs() < 1e-4, "{part}");
    let volume = |r: super::BooleanResult| solid_properties(r.solid().unwrap()).unwrap().volume;
    let common = volume(intersect(&ring, &block).unwrap());
    let rest = volume(subtract(&ring, &block).unwrap());
    assert!((common / part - 1.0).abs() < 1e-6, "{common}");
    assert!((rest / (whole - part) - 1.0).abs() < 1e-6, "{rest}");
    identities("ring / block on its hole", &ring, whole, &block, 12_000.0);
}

/// The ring turned about its axis: the seams lie elsewhere, and a loop may meet
/// no vertex but its own.
#[test]
fn the_seams_of_the_ring_do_not_matter() {
    let block = bx([4.0, -10.0, -10.0], [30.0, 20.0, 20.0]);
    for turn in [0.4, 1.3, PI] {
        let (s, c) = f64::sin_cos(turn);
        let mut frame = at(0.0, 0.0, 0.0);
        (frame.x, frame.y) = (glam::DVec3::new(c, s, 0.0), glam::DVec3::new(-s, c, 0.0));
        let ring = make_torus(&frame, 6.0, 2.0).unwrap();
        let common = intersect(&ring, &block).unwrap();
        let common = solid_properties(common.solid().unwrap()).unwrap().volume;
        assert!((common / beyond() - 1.0).abs() < 1e-6, "{turn}: {common}");
    }
}
