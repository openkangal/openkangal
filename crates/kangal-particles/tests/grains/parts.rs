// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the tests are made of.

use glam::DVec3;
use kangal_particles::grains::{run, Kind, More, Outcome, Rub, Settings, Shape, Study, Stuff};
use kangal_particles::{Room, Wall};

pub const G: f64 = 9.81;

pub fn rub(bounce: f64, friction: f64, rolling: f64) -> Rub {
    Rub {
        bounce,
        friction,
        rolling,
        sticky: 0.0,
        soft: false,
    }
}

/// Balls of `radius` on walls of the same material, with nothing in it yet.
pub fn study(radius: f64, young: f64, rub: Rub) -> Study {
    Study {
        stuffs: vec![Stuff {
            name: "glass".into(),
            young,
            poisson: 0.25,
            density: 2500.0,
        }],
        rubs: vec![vec![rub]],
        kinds: vec![Kind {
            shape: Shape::ball(radius),
            stuff: 0,
            sizes: [1.0, 1.0],
        }],
        walls: Vec::new(),
        start: Vec::new(),
        inflows: Vec::new(),
        gravity: DVec3::new(0.0, 0.0, -G),
        room: Room {
            lo: DVec3::splat(-10.0),
            hi: DVec3::splat(10.0),
        },
        end: 1.0,
        more: More::default(),
    }
}

pub fn followed(study: &Study, settings: &Settings) -> Outcome {
    run(study, settings, &mut |_| true).unwrap()
}

/// A flat piece with four corners, one after the other.
pub fn quad(name: &str, corners: [DVec3; 4]) -> Wall {
    Wall {
        name: name.into(),
        points: corners.to_vec(),
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        ..Wall::default()
    }
}

/// Level, `half` to each side.
pub fn floor(half: f64, z: f64) -> Wall {
    let at = |x: f64, y: f64| DVec3::new(x * half, y * half, z);
    quad(
        "floor",
        [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)],
    )
}

/// The four sides of an upright shaft from `lo` to `hi`, without ends.
pub fn shaft(lo: DVec3, hi: DVec3) -> Wall {
    let at = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    let mut points = Vec::new();
    for z in [lo.z, hi.z] {
        points.extend([
            at(lo.x, lo.y, z),
            at(hi.x, lo.y, z),
            at(hi.x, hi.y, z),
            at(lo.x, hi.y, z),
        ]);
    }
    let side = |i: u32| {
        let j = (i + 1) % 4;
        [[i, j, j + 4], [i, j + 4, i + 4]]
    };
    Wall {
        name: "shaft".into(),
        points,
        triangles: (0..4).flat_map(side).collect(),
        ..Wall::default()
    }
}

/// A cubic lattice of places from `lo` to `hi`, `apart` from each other.
pub fn lattice(lo: DVec3, hi: DVec3, apart: f64) -> Vec<DVec3> {
    let n = ((hi - lo) / apart).floor().to_array().map(|n| n as usize);
    let mut out = Vec::new();
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                out.push(lo + apart * (DVec3::new(i as f64, j as f64, k as f64) + 0.5));
            }
        }
    }
    out
}
