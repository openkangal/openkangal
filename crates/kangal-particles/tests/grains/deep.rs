// SPDX-License-Identifier: AGPL-3.0-or-later
//! What grains do beside pushing and rubbing, against numbers by hand
//! (docs/design/bulk-grains-in-depth.md).

use crate::parts::{floor, followed, lattice, rub, shaft, study, G};
use glam::DVec3;
use kangal_particles::grains::{
    filled, through_contact, untied, Bond, Breaks, Damp, Grain, Kind, Met, Seen, Settings, Shape,
    Stone, Study, Warm,
};
use kangal_particles::{Hinge, Motion, Wall};
use std::f64::consts::PI;

const R: f64 = 0.005;

/// A sharp block on a floor that is tilted by `degrees`: the weight is. How it
/// is after `time`, seen from the floor.
fn on_slope(degrees: f64, size: DVec3, friction: f64, time: f64) -> Seen {
    let mut s = study(R, 1e8, rub(0.5, friction, 0.0));
    s.kinds[0].shape = Shape::sharp(size).unwrap();
    s.walls.push(floor(0.2, 0.0));
    let (sin, cos) = degrees.to_radians().sin_cos();
    s.gravity = G * DVec3::new(sin, 0.0, -cos);
    // As deep as it lies in the end.
    let by_area = 2500.0 * size.z * G * cos;
    let stiff = 1e8 / (2.0 * (1.0 - 0.0625)) / (0.5 * size.length());
    let grain = Grain::at(0, DVec3::Z * (0.5 * size.z - by_area / stiff));
    s.start.push(grain);
    s.end = time;
    let out = followed(&s, &Settings::default());
    out.frames.last().unwrap().grains[0]
}

/// It slides from the angle of friction on, tan 21.8 degrees = 0.4, and does
/// not roll.
#[test]
fn a_block_slides_from_the_angle_of_friction_on() {
    let flat = DVec3::new(0.02, 0.02, 0.01);
    let slope = 30f64.to_radians();
    let want = G * (slope.sin() - 0.4 * slope.cos()) * 0.05;
    let own = on_slope(30.0, flat, 0.4, 0.05).velocity;
    assert!((own.x / want - 1.0).abs() < 0.01, "{own} for {want}");
    assert!(own.y.abs() < 1e-3 * want);
    assert!(on_slope(20.0, flat, 0.4, 0.05).velocity.length() < 1e-3);
}

/// 10 wide and 30 high it tips from 18.4 degrees on.
#[test]
fn a_tall_block_tips() {
    let tall = DVec3::new(0.01, 0.01, 0.03);
    let tilt = |degrees: f64, time: f64| {
        let turn = on_slope(degrees, tall, 0.8, time).turn;
        // Its axes may be named another way: how far any is off the upright.
        let ups = [DVec3::X, DVec3::Y, DVec3::Z].map(|v| (turn * v).z.abs());
        ups.into_iter().fold(0.0, f64::max).acos().to_degrees()
    };
    let (stands, falls) = (tilt(14.0, 0.2), tilt(22.0, 0.1));
    assert!(stands < 1.0 && falls > 3.0, "{stands} and {falls}");
}

/// Blocks thrown on each other come to rest and do not sink in.
#[test]
fn blocks_lie_on_each_other() {
    let mut s = study(R, 1e7, rub(0.3, 0.5, 0.0));
    s.kinds[0].shape = Shape::sharp(DVec3::splat(0.01)).unwrap();
    s.walls = vec![
        floor(0.02, 0.0),
        shaft(DVec3::new(-0.02, -0.02, 0.0), DVec3::new(0.02, 0.02, 0.2)),
    ];
    let places = lattice(
        DVec3::new(-0.02, -0.02, 0.0),
        DVec3::new(0.02, 0.02, 0.08),
        0.0185,
    );
    s.start = filled(&s, 0, &places, None, 0, 3);
    s.end = 0.8;
    let out = followed(&s, &Settings::default());
    let last = out.frames.last().unwrap();
    assert_eq!(last.grains.len(), places.len(), "none is lost");
    let speed = |g: &Seen| g.velocity.length();
    let fast = last.grains.iter().map(speed).fold(0.0, f64::max);
    assert!(fast < 0.03, "{fast}");
    // None lies lower than on a face.
    let low = (last.grains.iter()).map(|g| g.at.z).fold(1.0, f64::min);
    assert!(low > 0.0049, "{low}");
    // Edge on edge they share 2/3 d³, so a blow holds E d⁴ / 6 R: the 1.2 mJ of a fall of 50 mm
    // are there at 0.21 R. Runs worked out apart, with other ways to begin, had 0.06 to 0.11.
    assert!(out.deepest < 0.21, "{}", out.deepest);
}

/// 1 g from 0.1 m that comes back at half its speed: each blow loses three
/// quarters, all together what the ball had.
#[test]
fn blows_lose_what_was_there() {
    let mut s = study(R, 1e7, rub(0.5, 0.3, 0.0));
    let mass = 2500.0 * 4.0 / 3.0 * PI * R.powi(3);
    s.walls.push(floor(0.1, 0.0));
    s.start.push(Grain::at(0, DVec3::Z * (0.1 + R)));
    s.end = 0.6;
    let out = followed(&s, &Settings::default());
    assert_eq!(out.blows.len(), 1);
    let own = &out.blows[0];
    assert_eq!(own.met, Met::Wall(0));
    let had = mass * G * 0.1;
    assert!((own.lost[0] / had - 1.0).abs() < 0.02, "{own:?}");
    assert!((own.energy / (had / 0.75) - 1.0).abs() < 0.02, "{own:?}");
    let first = own.spectrum().last().unwrap().0;
    assert!((first / had).log10().abs() < 0.06, "{first:e} for {had:e}");
    let work = out.work.unwrap();
    assert!((work.weight / had - 1.0).abs() < 0.01);
    assert!(work.off().abs() < 0.02, "{work:?}");
}

/// Water is neither made nor lost while grains tumble, and damp ones hold
/// together where dry ones roll apart.
#[test]
fn water_stays_and_holds() {
    let spread = |damp: Option<Damp>| {
        let mut s = study(0.001, 5e6, rub(0.3, 0.4, 0.05));
        s.more.damp = damp;
        s.walls.push(floor(0.1, 0.0));
        let half = DVec3::new(0.004, 0.004, 0.0);
        // Each a little on its way: grains right above each other would stay there, dry ones too.
        let places = lattice(-half, half + DVec3::Z * 0.012, 0.002_02);
        s.start = filled(&s, 0, &places, None, 0, 3);
        s.end = 0.15;
        let out = followed(&s, &Settings::default());
        let water: Vec<f64> = out.samples.iter().map(|s| s.water).collect();
        assert!(water
            .iter()
            .all(|w| (w - water[0]).abs() <= 1e-12 * water[0]));
        let last = &out.frames.last().unwrap().grains;
        let far = last.iter().map(|g| g.at.truncate().length_squared());
        ((far.sum::<f64>() / last.len() as f64).sqrt(), water[0])
    };
    let (dry, none) = spread(None);
    let (damp, water) = spread(Some(Damp {
        share: 0.01,
        density: 1000.0,
        tension: 0.072,
        wetting: 0.0,
        viscosity: 1e-3,
    }));
    assert!(none == 0.0 && water > 0.0);
    // Worked out apart: 9.1 to 9.7 mm against 2.7 to 3.7 mm.
    assert!(damp < 0.6 * dry, "{damp} against {dry}");
}

/// A ball on a warm floor follows it by what its contact leads.
#[test]
fn a_ball_warms_up_on_a_floor() {
    let mut s = study(R, 1e7, rub(0.3, 0.3, 0.0));
    s.walls.push(floor(0.1, 0.0));
    let mass = 2500.0 * 4.0 / 3.0 * PI * R.powi(3);
    let stiff = 4.0 / 3.0 * 1e7 / (2.0 * (1.0 - 0.0625)) * R.sqrt();
    let depth = (mass * G / stiff).powf(2.0 / 3.0);
    s.start.push(Grain {
        temperature: 0.0,
        ..Grain::at(0, DVec3::Z * (R - depth))
    });
    let holds = mass * 800.0;
    let leads = through_contact((R * depth).sqrt(), 1.0, 1.0);
    s.more.warm = Some(Warm {
        conductivity: vec![1.0],
        capacity: vec![800.0],
        inflows: Vec::new(),
        walls: vec![Some(100.0)],
        gas: None,
        softer: 1.0,
        until: holds / leads,
    });
    s.end = 0.2;
    let out = followed(&s, &Settings::default());
    assert_eq!(
        out.later.map(|t| (t * leads / holds * 1e6).round()),
        Some(1e6)
    );
    let want = 100.0 * (1.0 - (-1.0f64).exp());
    let own = out.frames.last().unwrap().grains[0].temperature;
    // The steps of the heat are a fifth of its time.
    assert!((own / want - 1.0).abs() < 0.02, "{own} for {want}");
    let curve: Vec<f64> = out.samples.iter().filter_map(|s| s.temperature).collect();
    assert!(curve.windows(2).all(|w| w[0] <= w[1]));
}

/// Stones that fall one by one: as many break as drop tests say.
#[test]
fn as_many_stones_break_as_the_blow_is_hard() {
    let mut s = study(0.0015, 1e8, rub(0.1, 0.3, 0.0));
    let stone = Stone {
        energy: 43.4,
        size: 3.48e-3,
        power: 1.61,
        spread: 0.4,
        finest: 38.8,
        grows: 0.018,
        tires: 5.0,
    };
    s.more.breaks = Some(Breaks {
        stone,
        coarser: 1.0,
    });
    s.walls.push(floor(0.2, 0.0));
    let down = DVec3::NEG_Z * (2.0 * 100f64).sqrt();
    for i in 0..900 {
        let at = DVec3::new(f64::from(i % 30), f64::from(i / 30), 0.0) * 0.01;
        s.start.push(Grain {
            velocity: down,
            ..Grain::at(0, at + DVec3::new(-0.145, -0.145, 0.002))
        });
    }
    s.end = 1e-3;
    let out = followed(&s, &Settings::default());
    let broken: f64 = out.broken.iter().map(|b| b.mass).sum();
    let want = stone.broken(100.0, 0.003);
    let own = broken / out.whole;
    // 900 of them: chance is 1.7 %.
    assert!((own - want).abs() < 0.06, "{own} for {want}");
    let tenth = out.broken[0].tenth;
    assert!((tenth / 0.7025 - 1.0).abs() < 0.02, "{tenth}");
}

/// A flap on a spring goes down by its own weight and that of the ball on it.
#[test]
fn a_flap_gives_way_to_what_lies_on_it() {
    let mut s = study(R, 1e7, rub(0.1, 5.0, 1.0));
    let (long, half, thick) = (0.1, 0.03, 0.002);
    let corner = |i: usize| {
        let y = if i & 2 == 0 { -half } else { half };
        let z = if i & 4 == 0 { -thick } else { 0.0 };
        DVec3::new(if i & 1 == 0 { 0.0 } else { long }, y, z)
    };
    let sides: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut flap = Wall {
        name: "flap".into(),
        points: (0..8).map(corner).collect(),
        triangles: (sides.iter())
            .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]])
            .collect(),
        ..Wall::default()
    };
    let own = Hinge::of(&flap, 2000.0, DVec3::ZERO, DVec3::Y);
    assert!((own.mass - 2000.0 * long * 2.0 * half * thick).abs() < 1e-12);
    let hinge = Hinge {
        spring: 0.5,
        slows: 0.02,
        ..own
    };
    flap.motion = Motion::Swings(hinge);
    s.walls.push(flap);
    s.start.push(Grain::at(0, DVec3::new(0.06, 0.0, R)));
    s.end = 1.0;
    let out = followed(&s, &Settings::default());
    let last = out.samples.last().unwrap();
    let ball = 2500.0 * 4.0 / 3.0 * PI * R.powi(3);
    let want = G * (ball * 0.06 + own.mass * 0.05) / hinge.spring;
    assert!(
        (last.turned[0] / want - 1.0).abs() < 0.03,
        "{last:?}, {want}"
    );
}

/// A straw of balls: held together it is still one after a fall, and a weak one
/// snaps.
#[test]
fn a_straw_holds_or_snaps() {
    let fall = |pull: f64| -> (usize, Study) {
        let mut s = study(R, 1e7, rub(0.3, 0.4, 0.0));
        s.kinds[0].shape = Shape::row(0.001, 8).unwrap();
        s.kinds.push(Kind {
            shape: Shape::ball(0.001),
            ..s.kinds[0].clone()
        });
        s.walls.push(floor(0.1, 0.0));
        s.start.push(Grain {
            turn: glam::DQuat::from_rotation_y(0.7),
            velocity: DVec3::NEG_Z * 2.0,
            ..Grain::at(0, DVec3::Z * 0.01)
        });
        let bond = Bond {
            grains: [0, 0],
            radius: 0.0005,
            young: 1e8,
            poisson: 0.3,
            pull,
            shear: pull,
        };
        untied(&mut s, 0, 1, bond);
        s.end = 0.05;
        let out = followed(&s, &Settings::default());
        assert!(out.work.is_none());
        (out.snapped, s)
    };
    let (snapped, s) = fall(f64::INFINITY);
    assert_eq!((snapped, s.start.len(), s.more.bonds.len()), (0, 8, 7));
    assert!(fall(1e4).0 > 0);
}
