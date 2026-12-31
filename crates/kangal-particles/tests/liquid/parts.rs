// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the tests are made of.

use glam::DVec3;
use kangal_particles::liquid::{run, Liquid, Outcome, Settings, Study};
use kangal_particles::{Room, Wall};

pub const G: f64 = 9.81;
pub const WATER: Liquid = Liquid {
    density: 1000.0,
    viscosity: 1e-3,
};

/// Water from (0, 0, 0) to `size`, in the open box `walls`.
pub fn water(spacing: f64, size: DVec3, walls: Vec<Wall>) -> Study {
    Study {
        liquid: WATER,
        spacing,
        walls,
        start: lattice(size, spacing),
        inflows: Vec::new(),
        gravity: DVec3::NEG_Z * G,
        room: Room {
            lo: DVec3::splat(-10.0),
            hi: DVec3::splat(10.0),
        },
        end: 1.0,
    }
}

pub fn lattice(size: DVec3, spacing: f64) -> Vec<DVec3> {
    let n = (size / spacing).round().to_array().map(|n| n as usize);
    let mut out = Vec::new();
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                out.push(spacing * (DVec3::new(i as f64, j as f64, k as f64) + 0.5));
            }
        }
    }
    out
}

pub fn followed(study: &Study, settings: &Settings) -> Outcome {
    run(study, settings, &mut |_| true).unwrap()
}

/// Bottom, and the four sides as one wall, of a box from 0 to `size`.
pub fn tank(size: DVec3) -> Vec<Wall> {
    let at = |x: f64, y: f64, z: f64| DVec3::new(x, y, z) * size;
    let bottom = Wall {
        name: "bottom".into(),
        points: vec![
            at(0.0, 0.0, 0.0),
            at(1.0, 0.0, 0.0),
            at(1.0, 1.0, 0.0),
            at(0.0, 1.0, 0.0),
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        ..Wall::default()
    };
    let mut points = bottom.points.clone();
    points.extend(bottom.points.iter().map(|p| *p + DVec3::Z * size.z));
    let side = |i: u32| {
        let j = (i + 1) % 4;
        [[i, j, j + 4], [i, j + 4, i + 4]]
    };
    let sides = Wall {
        name: "sides".into(),
        points,
        triangles: (0..4).flat_map(side).collect(),
        ..Wall::default()
    };
    vec![bottom, sides]
}

/// The box of [`tank`] shut from above.
pub fn lid(size: DVec3) -> Wall {
    let mut lid = tank(size).swap_remove(0);
    lid.name = "lid".into();
    lid.points.iter_mut().for_each(|p| p.z = size.z);
    lid
}

/// A body with the outline `outline` (x, z) from y = `lo` to `hi`, which goes
/// once around the origin.
pub fn prism(outline: &[[f64; 2]], lo: f64, hi: f64) -> Wall {
    let n = outline.len() as u32;
    let mut points = Vec::new();
    for y in [lo, hi] {
        points.extend(outline.iter().map(|p| DVec3::new(p[0], y, p[1])));
        points.push(DVec3::Y * y);
    }
    let far = n + 1;
    let around = |i: u32| {
        let j = (i + 1) % n;
        [
            [i, j, j + far],
            [i, j + far, i + far],
            [i, j, n],
            [i + far, j + far, n + far],
        ]
    };
    Wall {
        name: "prism".into(),
        points,
        triangles: (0..n).flat_map(around).collect(),
        ..Wall::default()
    }
}
