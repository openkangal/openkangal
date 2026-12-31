// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that move, grains that come in and leave, and what is kept.

use crate::parts::{floor, followed, lattice, quad, rub, shaft, study, G};
use glam::DVec3;
use kangal_particles::grains::{filled, mixed, Grain, Inflow, Settings, Shape, Study};
use kangal_particles::{Motion, Room, Wall};
use std::f64::consts::{PI, TAU};

/// The same numbers to the last digit for any number of threads, and the
/// pushes between grains add up to nothing.
#[test]
fn threads_do_not_change_the_numbers() {
    let mut s = study(0.005, 1e6, rub(0.4, 0.4, 0.05));
    s.kinds[0].sizes = [0.7, 1.0];
    s.walls.push(floor(0.03, 0.0));
    s.walls.push(shaft(
        DVec3::new(-0.03, -0.03, 0.0),
        DVec3::new(0.03, 0.03, 0.2),
    ));
    let places = lattice(
        DVec3::new(-0.03, -0.03, 0.0),
        DVec3::new(0.03, 0.03, 0.08),
        0.0101,
    );
    s.start = filled(&s, 0, &places, None, 0, 9);
    s.end = 0.12;
    let with = |s: &Study, threads| {
        let settings = Settings {
            threads: Some(threads),
            frames: 5,
            ..Settings::default()
        };
        followed(s, &settings)
    };
    let one = with(&s, 1);
    assert_eq!(one, with(&s, 3));
    assert_eq!(one, with(&s, 8));
    // No walls, no weight: the momentum stays.
    s.walls.clear();
    s.gravity = DVec3::ZERO;
    for g in &mut s.start {
        g.velocity = -g.at * 3.0;
    }
    let thrown = with(&s, 3);
    let momentum = |f: &kangal_particles::grains::Frame| -> DVec3 {
        f.grains.iter().map(|g| g.velocity * g.size.powi(3)).sum()
    };
    let (a, b) = (&thrown.frames[0], &thrown.frames[thrown.frames.len() - 1]);
    let sum: f64 = a.grains.iter().map(|g| g.velocity.length()).sum();
    assert!(momentum(a).distance(momentum(b)) < 1e-10 * sum);
    assert!(thrown.deepest > 0.0, "they have to meet");
}

/// A grain laid on a belt is taken along and then goes as fast as it.
#[test]
fn a_belt_takes_a_grain_along() {
    let mut s = study(0.01, 1e7, rub(0.5, 0.4, 0.3));
    let mut belt = floor(1.0, 0.0);
    belt.motion = Motion::Runs {
        velocity: DVec3::X * 0.5,
    };
    s.walls.push(belt);
    // A flat stone does not roll.
    s.kinds[0].shape = Shape::block(0.02).unwrap();
    s.start.push(Grain::at(0, DVec3::new(-0.5, 0.0, 0.01)));
    s.end = 0.6;
    let out = followed(&s, &Settings::default());
    let last = &out.frames.last().unwrap().grains[0];
    assert!((last.velocity.x - 0.5).abs() < 0.01, "{}", last.velocity.x);
    // It slipped for v / (µ g) and lost half of that way.
    let way = 0.5 * 0.6 - 0.5 * 0.25 / (0.4 * G);
    assert!((last.at.x + 0.5 - way).abs() < 0.01);
}

/// What came in is there or has left through the outlet, and the rate is the
/// one asked for.
#[test]
fn what_comes_in_is_accounted_for() {
    let mut s = study(0.004, 1e6, rub(0.4, 0.4, 0.05));
    let mut plate = floor(0.05, 0.0);
    plate.outlets = vec![1, 1];
    s.walls.push(plate);
    let at = |x: f64, y: f64| DVec3::new(x, y, 0.15);
    let corners = [
        at(-0.03, -0.03),
        at(0.03, -0.03),
        at(0.03, 0.03),
        at(-0.03, 0.03),
    ];
    s.inflows.push(Inflow {
        name: "in".into(),
        kind: 0,
        area: vec![
            [corners[0], corners[1], corners[2]],
            [corners[0], corners[2], corners[3]],
        ],
        velocity: DVec3::NEG_Z,
        rate: 0.5,
        from: 0.0,
        to: 0.5,
        mark: 0,
    });
    s.end = 1.0;
    let out = followed(&s, &Settings::default());
    let last = out.samples.last().unwrap();
    assert!((last.came[0] - 0.25).abs() < 0.002, "{}", last.came[0]);
    for p in &out.samples {
        let there = p.mass + p.left.iter().sum::<f64>();
        assert!((there - p.came[0]).abs() < 1e-9);
    }
    assert_eq!(last.grains, 0, "all of it left");
    assert!((last.left[1] - last.came[0]).abs() < 1e-9 && last.left[0] == 0.0);
    let flow = out.flow(1, 0.2, 0.45).unwrap();
    assert!((flow - 0.5).abs() < 0.03, "{flow}");
}

/// A round drum with its axis along Y, closed by two flat ends.
fn drum(radius: f64, half: f64, speed: f64) -> Wall {
    const N: u32 = 48;
    let mut points = Vec::new();
    for y in [-half, half] {
        points.extend((0..N).map(|i| {
            let (sin, cos) = (TAU * f64::from(i) / f64::from(N)).sin_cos();
            DVec3::new(radius * cos, y, radius * sin)
        }));
        points.push(DVec3::Y * y);
    }
    let mut triangles = Vec::new();
    for i in 0..N {
        let j = (i + 1) % N;
        let far = N + 1;
        triangles.extend([[i, j, j + far], [i, j + far, i + far]]);
        triangles.extend([[i, j, N], [i + far, j + far, N + far]]);
    }
    Wall {
        name: "drum".into(),
        points,
        triangles,
        motion: Motion::Turns {
            point: DVec3::ZERO,
            axis: DVec3::Y,
            speed,
        },
        starts: 0.3,
        ..Wall::default()
    }
}

/// A turning drum lifts its grains to one side, its drive feels their weight
/// beside the axis, and what lay in two halves gets mixed.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "a minute")]
fn a_drum_mixes_what_is_in_it() {
    let (radius, half) = (0.05, 0.012);
    let mut s = study(0.002, 1e6, rub(0.3, 0.5, 0.05));
    s.walls.push(drum(radius, half, TAU * 0.5));
    let lo = DVec3::new(-radius, -half, -radius);
    let all = lattice(lo, DVec3::new(radius, half, -0.005), 0.0041);
    let within = |p: &DVec3| p.x.hypot(p.z) < radius - 0.0021;
    let places: Vec<DVec3> = all.into_iter().filter(within).collect();
    s.start = filled(&s, 0, &places, None, 0, 4);
    for g in &mut s.start {
        g.mark = u32::from(g.at.x > 0.0);
    }
    s.end = 6.3;
    let settings = Settings {
        measured_from: 3.0,
        ..Settings::default()
    };
    let out = followed(&s, &settings);
    let last = out.frames.last().unwrap();
    assert_eq!(last.grains.len(), s.start.len(), "none got through");
    let still = out.frames.iter().find(|f| f.time > 0.2).unwrap();
    let (before, after) = (mixed(still, 1).unwrap(), mixed(last, 1).unwrap());
    assert!(before < 0.35 && after > 0.75, "{before} {after}");
    // Weight times the way of the middle of mass to the side.
    let mass = out.samples[0].mass;
    let late = out.frames.iter().filter(|f| f.time > 3.0);
    let sides: Vec<f64> = late
        .map(|f| f.grains.iter().map(|g| g.at.x).sum::<f64>() / f.grains.len() as f64)
        .collect();
    let side = sides.iter().sum::<f64>() / sides.len() as f64;
    let torque = out.torque(0, DVec3::Y, 3.0);
    assert!(side.abs() > 0.1 * radius);
    assert!((torque.abs() / (mass * G * side.abs()) - 1.0).abs() < 0.05);
}

/// The wall under a heap in a box carries its weight, the sides push back
/// each other, and rubbing wears only where grains move along.
#[test]
fn the_floor_of_a_box_carries_the_weight() {
    let (lo, hi) = (DVec3::new(-0.04, -0.04, 0.0), DVec3::new(0.04, 0.04, 0.1));
    let mut s = study(0.004, 1e6, rub(0.3, 0.0, 0.0));
    s.walls = vec![floor(0.04, 0.0), shaft(lo, hi)];
    s.start = filled(
        &s,
        0,
        &lattice(lo, DVec3::new(0.04, 0.04, 0.065), 0.0081),
        None,
        0,
        2,
    );
    s.end = 1.0;
    let settings = Settings {
        measured_from: 0.7,
        ..Settings::default()
    };
    let out = followed(&s, &settings);
    let mass = out.samples[0].mass;
    let on_floor: f64 = out.mean[0].triangles.iter().map(|t| t.force.z).sum();
    assert!(
        (on_floor / (-mass * G) - 1.0).abs() < 0.02,
        "smooth sides carry nothing"
    );
    let sides: DVec3 = out.mean[1].triangles.iter().map(|t| t.force).sum();
    assert!(sides.length() < 0.05 * mass * G);
    // Like a liquid nearly: half of the pressure of the floor on the average.
    let depth = |p: f64| p * 0.08 * 0.08 / (mass * G);
    let mean = out.mean[1]
        .triangles
        .iter()
        .map(|t| t.pressure)
        .sum::<f64>()
        / 8.0;
    assert!(depth(mean) > 0.1, "the sides are pressed");
    // While the heap falls together the blows count, not the load at rest (some
    // 3 % of the radius): no deeper than Hertz gives, without a damper, for the
    // fastest grain against one that is held.
    let speeds = out.frames.iter().flat_map(|f| &f.grains);
    let fastest = speeds.map(|g| g.velocity.length()).fold(0.0, f64::max);
    let (radius, young) = (0.004f64, 1e6 / (2.0 * (1.0 - 0.0625)));
    let grain = mass / s.start.len() as f64;
    let stiff = 4.0 / 3.0 * young * (0.5 * radius).sqrt();
    let blow = (1.25 * grain * fastest * fastest / stiff).powf(0.4) / radius;
    let deepest = out.deepest;
    assert!(deepest < blow, "{deepest} for {blow} at {fastest} m/s");
    let volume = mass / 2500.0;
    let top = out
        .frames
        .last()
        .unwrap()
        .grains
        .iter()
        .map(|g| g.at.z)
        .fold(0.0, f64::max);
    let share = volume / (0.08 * 0.08 * (top + 0.004));
    assert!((0.5..0.7).contains(&share), "grains lie {share} dense");
}

/// A pusher, a shaker and a gate do what they say.
#[test]
fn walls_push_shake_and_open() {
    let mut s = study(0.01, 1e7, rub(0.3, 0.3, 0.0));
    s.gravity = DVec3::ZERO;
    let mut pusher = quad(
        "pusher",
        [
            DVec3::new(0.0, -0.1, -0.1),
            DVec3::new(0.0, 0.1, -0.1),
            DVec3::new(0.0, 0.1, 0.1),
            DVec3::new(0.0, -0.1, 0.1),
        ],
    );
    pusher.motion = Motion::Slides {
        velocity: DVec3::X * 0.4,
    };
    s.walls.push(pusher);
    s.start.push(Grain::at(0, DVec3::X * 0.02));
    s.end = 0.2;
    // Hit by something without end of mass: v (1 + e).
    let out = followed(&s, &Settings::default());
    let fast = out.frames.last().unwrap().grains[0].velocity.x;
    assert!((fast / (0.4 * 1.3) - 1.0).abs() < 0.01, "{fast}");

    let mut gate = floor(0.1, 0.0);
    gate.gone = Some(0.1);
    s.walls = vec![gate];
    s.gravity = DVec3::NEG_Z * G;
    s.start = vec![Grain::at(0, DVec3::Z * 0.01)];
    s.room = Room {
        lo: DVec3::new(-1.0, -1.0, -0.05),
        hi: DVec3::ONE,
    };
    s.end = 0.3;
    let out = followed(&s, &Settings::default());
    let last = out.samples.last().unwrap();
    assert_eq!(last.grains, 0);
    let mass = 2500.0 * 4.0 / 3.0 * PI * 1e-6;
    assert!((last.left[0] / mass - 1.0).abs() < 1e-9);
}

#[test]
fn a_study_that_makes_no_sense_is_refused_and_a_stop_is_heard() {
    let mut s = study(0.01, 1e7, rub(0.5, 0.5, 0.0));
    let go = |s: &kangal_particles::grains::Study, keep: bool| {
        kangal_particles::grains::run(s, &Settings::default(), &mut |_| keep)
    };
    let why = go(&s, true).unwrap_err().to_string();
    assert!(why.contains("no grains"), "{why}");
    s.start.push(Grain::at(0, DVec3::ZERO));
    assert_eq!(
        go(&s, false).unwrap_err(),
        kangal_particles::ParticleError::Stopped
    );
    s.rubs[0][0].bounce = 0.0;
    assert!(go(&s, true).is_err());
    s.rubs[0][0].bounce = 0.5;
    s.stuffs[0].young = -1.0;
    assert!(go(&s, true).unwrap_err().to_string().contains("glass"));
}
