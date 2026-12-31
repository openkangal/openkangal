// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies whose faces nearly coincide: 1e-6 to 1e-4 mm apart, turned by as
//! little. The result is right or refused, never a wrong solid.

use super::*;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cylinder};
use crate::transform::Transform;
use glam::DVec3;

fn volume(r: &BooleanResult) -> f64 {
    match r {
        BooleanResult::Empty => 0.0,
        BooleanResult::Solid { solid, .. } => {
            assert_eq!(check_solid(solid), Ok(()));
            solid_properties(solid).unwrap().volume
        }
    }
}

/// The three operations on `a` and `b`, which have nearly the common volume
/// `common`: how many gave a result. A result that is not right fails.
fn judged(name: &str, a: &Solid, b: &Solid, common: f64, slack: f64) -> usize {
    let whole = |s: &Solid| solid_properties(s).unwrap().volume;
    let (va, vb) = (whole(a), whole(b));
    let want = [va + vb - common, va - common, common];
    let made = [unite(a, b), subtract(a, b), intersect(a, b)];
    let mut right = 0;
    for (k, (r, want)) in made.iter().zip(want).enumerate() {
        match r {
            Ok(r) => {
                let v = volume(r);
                assert!((v - want).abs() < slack, "{name}, {k}: {v}, not {want}");
                right += 1;
            }
            Err(e) => println!("{name}, {k}: {e}"),
        }
    }
    right
}

fn boxed(size: DVec3) -> Solid {
    make_box(&Frame::WORLD, size.x, size.y, size.z).unwrap()
}

/// Turned by `turn` (rad about each axis) and moved by `by`.
fn nudged(s: &Solid, turn: DVec3, by: DVec3) -> Solid {
    let axis = |a: DVec3, t: f64| Transform::rotation(DVec3::ZERO, a, t).unwrap();
    s.transformed(&axis(DVec3::X, turn.x))
        .transformed(&axis(DVec3::Y, turn.y))
        .transformed(&axis(DVec3::Z, turn.z))
        .transformed(&Transform::translation(by))
}

#[test]
fn a_box_laid_over_its_like_a_little_turned() {
    let size = DVec3::new(
        4.565_119_349_038_742,
        9.907_169_657_794_112,
        2.600_177_689_307_876,
    );
    let a = boxed(size);
    let turn = DVec3::new(-6.5944e-6, -2.518e-6, 7.0833e-6);
    let b = nudged(&a, turn, DVec3::new(3.836e-5, -2.474e-5, 2.692e-5));
    let right = judged("the like", &a, &b, size.element_product(), 0.01);
    assert_eq!(right, 3);
}

/// Boxes, plates and rods over their likes, from 1e-7 to 1e-3 mm apart.
#[test]
fn near_likes_give_the_right_result_or_none() {
    let mut state = 5u64;
    let mut r = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    let rod = make_cylinder(&Frame::WORLD, 5.0, 20.0).unwrap();
    let bodies = [
        ("block", boxed(DVec3::new(10.0, 8.0, 6.0))),
        ("plate", boxed(DVec3::new(120.0, 80.0, 2.0))),
        ("rod", rod),
    ];
    for (name, a) in &bodies {
        let common = solid_properties(a).unwrap().volume;
        let area = solid_properties(a).unwrap().area;
        for off in [1e-7, 1e-6, 3e-6, 1e-5, 3e-5, 1e-4, 1e-3] {
            let mut right = [0; 2];
            for k in 0..6 {
                let by = DVec3::new(r(), r(), r()) * off;
                let turned = k % 2;
                let turn = DVec3::new(r(), r(), r()) * (0.2 * off * turned as f64);
                let b = nudged(a, turn, by);
                let slack = 1e-6 + 40.0 * off * area;
                let what = format!("{name} {off:e} {k}");
                right[turned] += judged(&what, a, &b, common, slack);
            }
            println!(
                "{name} {off:e}: {} moved, {} turned too, of 9",
                right[0], right[1]
            );
        }
    }
}

/// A block set into the pocket it was cut from, a little beside it, and one
/// put on another whose top it nearly lies on.
#[test]
fn near_neighbours_give_the_right_result_or_none() {
    let base = boxed(DVec3::new(30.0, 20.0, 10.0));
    let top = make_box(
        &Frame {
            origin: DVec3::new(5.0, 5.0, 10.0),
            ..Frame::WORLD
        },
        12.0,
        9.0,
        7.0,
    )
    .unwrap();
    for off in [-1e-4, -3e-5, -1e-5, -3e-6, 3e-6, 1e-5, 3e-5, 1e-4] {
        for turn in [0.0, 1e-6, 5e-6] {
            let t = nudged(&top, DVec3::new(turn, -0.7 * turn, turn), DVec3::Z * off);
            let slack = 108.0 * (off.abs() + 40.0 * turn) + 1e-6;
            judged(&format!("on top {off:e} {turn:e}"), &base, &t, 0.0, slack);
        }
    }
}
