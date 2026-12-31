// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that turn in a liquid.

use crate::parts::{followed, lid, prism, tank, water};
use glam::DVec3;
use kangal_particles::liquid::{Frame, Liquid, Settings};
use kangal_particles::{Motion, Wall};
use std::f64::consts::TAU;

/// What a full drum that starts to turn has given its liquid after ν t / R² =
/// 0.03, 0.06, 0.1 and 0.2 of the angular momentum in the end: 1 - 8 Σ exp(-λ²
/// ν t / R²) / λ², λ being the places where J₁ is 0 (a long cylinder, G. K.
/// Batchelor, An Introduction to Fluid Dynamics (1967), 4.5).
const GIVEN: [[f64; 2]; 4] = [[0.03, 0.608], [0.06, 0.766], [0.1, 0.873], [0.2, 0.971]];

#[test]
fn a_thick_liquid_is_taken_along_by_a_drum() {
    let (radius, speed, cells) = (0.05, 2.0, 12.0);
    let dx = radius / cells;
    let long = 5.0 * dx;
    let thick = 0.05 * speed * radius * radius;
    let mut s = water(dx, DVec3::ZERO, Vec::new());
    s.liquid = Liquid {
        density: 1000.0,
        viscosity: 1000.0 * thick,
    };
    s.gravity = DVec3::ZERO;
    let round = |i: u32| {
        let (sin, cos) = (TAU * f64::from(i) / 72.0).sin_cos();
        [radius * cos, radius * sin]
    };
    let whole = prism(&(0..72).map(round).collect::<Vec<_>>(), 0.0, long);
    // Its round side turns; its ends are planes of symmetry.
    let part = |ends: bool| {
        let own = whole.triangles.chunks(4).flat_map(move |c| match ends {
            true => [c[2], c[3]],
            false => [c[0], c[1]],
        });
        Wall {
            triangles: own.collect(),
            slippery: ends,
            motion: Motion::Turns {
                point: DVec3::ZERO,
                axis: DVec3::Y,
                speed,
            },
            ..whole.clone()
        }
    };
    s.walls = vec![part(false), part(true)];
    s.walls[1].motion = Motion::Still;
    let n = 2 * cells as i32 + 2;
    for (j, k, i) in (0..5).flat_map(|j| (0..n).flat_map(move |k| (0..n).map(move |i| (j, k, i)))) {
        let place = |i: i32| (f64::from(i - n / 2) + 0.5) * dx;
        let p = DVec3::new(place(i), (f64::from(j) + 0.5) * dx, place(k));
        if p.x.hypot(p.z) < radius {
            s.start.push(p);
        }
    }
    s.end = 0.2 * radius * radius / thick;
    let settings = Settings {
        sticks: true,
        frames: 200,
        ..Settings::default()
    };
    let out = followed(&s, &settings);
    let given = |f: &Frame| {
        let own = f
            .parcels
            .iter()
            .map(|p| p.at.cross(p.velocity).y)
            .sum::<f64>();
        let round = f
            .parcels
            .iter()
            .map(|p| p.at.x.powi(2) + p.at.z.powi(2))
            .sum::<f64>();
        own / (speed * round)
    };
    for [at, want] in GIVEN {
        let time = at * radius * radius / thick;
        let f = out.frames.iter().find(|f| f.time >= 0.999 * time).unwrap();
        assert!((given(f) - want).abs() < 0.06, "{} for {want}", given(f));
    }
}

/// A toothed wheel that dips into oil throws it up, is braked by it, and loses
/// none of it through its teeth, the walls or the lid.
#[test]
fn a_gear_throws_oil() {
    let (root, tip, half) = (0.022, 0.03, 0.005);
    let (dx, level) = (0.0025, 0.0225);
    let size = DVec3::new(0.08, 0.02, 0.12);
    let mut s = water(dx, DVec3::new(size.x, size.y, level), tank(size));
    s.liquid = Liquid {
        density: 870.0,
        viscosity: 0.04,
    };
    let middle = DVec3::new(0.04, 0.01, 0.04);
    // Twelve teeth, four corners each.
    let corner = |i: u32| {
        let angle = TAU * f64::from(i) / 48.0;
        let far = if i % 4 < 2 { tip } else { root };
        [far * angle.cos(), far * angle.sin()]
    };
    let mut gear = prism(&(0..48).map(corner).collect::<Vec<_>>(), -half, half);
    gear.points.iter_mut().for_each(|p| *p += middle);
    gear.motion = Motion::Turns {
        point: middle,
        axis: DVec3::Y,
        speed: 60.0,
    };
    gear.starts = 0.05;
    s.walls.push(gear);
    // It throws higher than the box, over the rim of an open one.
    s.walls.push(lid(size));
    let clear = |p: &DVec3| {
        let d = *p - middle;
        d.x.hypot(d.z) > tip + 0.5 * dx || d.y.abs() > half + 0.5 * dx
    };
    s.start.retain(clear);
    s.end = 0.35;
    let settings = Settings {
        sticks: true,
        measured_from: 0.15,
        ..Settings::default()
    };
    let out = followed(&s, &settings);
    let highest = |lo: f64, hi: f64| {
        let own = out.samples.iter().filter(|p| p.time > lo && p.time < hi);
        own.map(|p| p.highest).fold(0.0, f64::max)
    };
    assert!(highest(0.0, 0.05) < level + 2.0 * dx);
    assert!(highest(0.1, 0.35) > level + 0.02, "{}", highest(0.1, 0.35));
    let late: Vec<f64> = (out.samples.iter().filter(|p| p.time > 0.15))
        .map(|p| p.walls[2][1].y)
        .collect();
    let brake = late.iter().sum::<f64>() / late.len() as f64;
    assert!(brake < 0.0, "the oil holds the wheel back: {brake}");
    let last = out.frames.last().unwrap();
    assert_eq!(last.parcels.len(), s.start.len());
    for p in &last.parcels {
        let d = p.at - middle;
        assert!(
            d.x.hypot(d.z) > 0.93 * root || d.y.abs() > 0.8 * half,
            "in the wheel"
        );
        assert!(p.at.cmpgt(DVec3::ZERO).all() && p.at.cmplt(size).all());
    }
}
