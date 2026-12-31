// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use std::f64::consts::{PI, TAU};

/// The skin of a shaft along x, stepped: from 0 to 200 of radius 10, with a
/// gear of radius 40 from 120 to 150; turned by `place`.
fn shaft(place: impl Fn(DVec3) -> DVec3) -> Skin {
    let radius = |x: f64| {
        if (120.0..=150.0).contains(&x) {
            40.0
        } else {
            10.0
        }
    };
    let (rings, round) = (41, 24);
    let mut skin = Skin::default();
    for i in 0..rings {
        let x = 200.0 * f64::from(i) / f64::from(rings - 1);
        for k in 0..round {
            let (s, c) = (TAU * f64::from(k) / f64::from(round)).sin_cos();
            let r = radius(x);
            skin.nodes.push(place(DVec3::new(x, r * c, r * s)));
        }
    }
    for i in 0..rings - 1 {
        for k in 0..round {
            let at = |i: i32, k: i32| (i * round + k % round) as u32;
            let [a, b, c, d] = [at(i, k), at(i, k + 1), at(i + 1, k + 1), at(i + 1, k)];
            skin.triangles.extend([[a, b, c], [a, c, d]]);
        }
    }
    skin
}

/// The free modes of a shaft, as functions of the place on it.
fn twist(p: DVec3) -> DVec3 {
    (DVec3::X * (PI * p.x / 200.0).cos()).cross(p) * 0.02
}

fn stretch(p: DVec3) -> DVec3 {
    // With what the sections give way by.
    let across = DVec3::new(0.0, p.y, p.z) * (PI * p.x / 200.0).sin() * 0.004;
    DVec3::X * (PI * p.x / 200.0).cos() + across
}

fn bend(p: DVec3) -> DVec3 {
    let k = PI / 200.0;
    let (s, c) = (k * p.x).sin_cos();
    DVec3::new(-k * c * p.y, s - 0.6, 0.0)
}

fn motion_of(skin: &Skin, moved: impl Fn(DVec3) -> DVec3) -> Option<Motion> {
    let shape = Shape::of(skin).expect("a skin");
    let moved: Vec<DVec3> = skin.nodes.iter().map(|p| moved(*p)).collect();
    shape.motion(&moved)
}

#[test]
fn a_shaft_with_a_gear_twists_stretches_and_bends() {
    let skin = shaft(|p| p);
    let is = |axis: DVec3, want: DVec3| axis.dot(want).abs() > 0.999;
    match motion_of(&skin, twist) {
        Some(Motion::Twists(a)) => assert!(is(a, DVec3::X), "{a}"),
        other => panic!("{other:?}"),
    }
    match motion_of(&skin, stretch) {
        Some(Motion::Stretches(a)) => assert!(is(a, DVec3::X), "{a}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(motion_of(&skin, bend), Some(Motion::Bends(DVec3::Y)));
}

/// The same shaft anywhere in space.
#[test]
fn the_axis_is_that_of_the_part_wherever_it_lies() {
    let axis = DVec3::new(1.0, 2.0, 0.5).normalize();
    let turn = glam::DQuat::from_rotation_arc(DVec3::X, axis);
    let skin = shaft(|p| turn * p + DVec3::new(300.0, -50.0, 20.0));
    let back = |p: DVec3| turn.inverse() * (p - DVec3::new(300.0, -50.0, 20.0));
    match motion_of(&skin, |p| turn * twist(back(p))) {
        Some(Motion::Twists(a)) => assert!(a.dot(axis).abs() > 0.999, "{a}"),
        other => panic!("{other:?}"),
    }
}

/// Moving or turning as a whole strains nothing, and walls that breathe are
/// neither of the three.
#[test]
fn a_part_that_moves_as_a_whole_does_none_of_these() {
    let skin = shaft(|p| p);
    assert_eq!(motion_of(&skin, |p| DVec3::X.cross(p) * 0.01), None);
    assert_eq!(motion_of(&skin, |_| DVec3::X), None);
    let breathes = |p: DVec3| {
        let round = p.z.atan2(p.y);
        DVec3::new(0.0, p.y, p.z) * (3.0 * round).cos()
    };
    assert_eq!(motion_of(&skin, breathes), None);
}

/// A flat plate held nowhere: its corners go up and down in turns.
#[test]
fn a_plate_twists_too() {
    let mut skin = Skin::default();
    for z in [0.0, 2.0] {
        for i in 0..21 {
            for k in 0..11 {
                skin.nodes
                    .push(DVec3::new(10.0 * f64::from(i), 10.0 * f64::from(k), z));
            }
        }
    }
    for layer in 0..2 {
        for i in 0..20 {
            for k in 0..10 {
                let at = |i: u32, k: u32| layer * 231 + i * 11 + k;
                let [a, b, c, d] = [at(i, k), at(i, k + 1), at(i + 1, k + 1), at(i + 1, k)];
                skin.triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
    let moved = |p: DVec3| DVec3::Z * ((p.x - 100.0) * (p.y - 50.0) / 5000.0);
    match motion_of(&skin, moved) {
        Some(Motion::Twists(a)) => assert!(a.x.abs() > 0.999, "{a}"),
        other => panic!("{other:?}"),
    }
}
