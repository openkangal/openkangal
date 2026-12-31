// SPDX-License-Identifier: AGPL-3.0-or-later
//! What runs out of a hopper with a flat bottom, against W. A. Beverloo,
//! H. A. Leniger, J. van de Velde, The flow of granular solids through
//! orifices, Chem. Eng. Sci. 15 (1961): W = C ρ √g (D - k d)^(5/2), with
//! C = 0.58 and k near 1.4 for smooth balls, ρ being the density of the heap.

use crate::parts::{floor, followed, lattice, rub, shaft, study, G};
use glam::DVec3;
use kangal_particles::grains::{filled, Settings};
use kangal_particles::Wall;
use std::f64::consts::TAU;

/// A square plate with a round hole, and the round lid in it.
fn bottom(half: f64, hole: f64) -> [Wall; 2] {
    const N: u32 = 32;
    let around = |i: u32| {
        let (sin, cos) = (TAU * f64::from(i) / f64::from(N)).sin_cos();
        DVec3::new(cos, sin, 0.0)
    };
    // Each ray from the hole out to the square.
    let out = |i: u32| {
        let way = around(i);
        way * (half / way.x.abs().max(way.y.abs()))
    };
    let mut points: Vec<DVec3> = (0..N).map(|i| hole * around(i)).collect();
    points.extend((0..N).map(out));
    let ring = |i: u32| {
        let j = (i + 1) % N;
        [[i, i + N, j + N], [i, j + N, j]]
    };
    let lid = (1..N - 1).map(|i| [0, i, i + 1]).collect();
    let plate = Wall {
        name: "plate".into(),
        points: points.clone(),
        triangles: (0..N).flat_map(ring).collect(),
        ..Wall::default()
    };
    let lid = Wall {
        name: "lid".into(),
        points,
        triangles: lid,
        gone: Some(0.3),
        ..Wall::default()
    };
    [plate, lid]
}

/// kg/s through a hole `wide` grains wide, by what Beverloo says.
fn flow(wide: f64, across: f64, high: f64) -> f64 {
    let d = 0.006;
    let half = 0.5 * across * d;
    let (lo, hi) = (
        DVec3::new(-half, -half, 0.0),
        DVec3::new(half, half, 2.0 * high * d),
    );
    let mut s = study(0.5 * d, 2e6, rub(0.5, 0.5, 0.02));
    s.kinds[0].sizes = [0.9, 1.1];
    s.walls.extend(bottom(half, 0.5 * wide * d));
    s.walls.push(shaft(lo, hi));
    let places = lattice(lo, DVec3::new(half, half, high * d), 1.11 * d);
    s.start = filled(&s, 0, &places, None, 0, 3);
    s.room.lo.z = -0.02;
    s.end = 0.8;
    let out = followed(&s, &Settings::default());
    // How dense they lie before the lid is taken away, below their top.
    let still = out.frames.iter().rfind(|f| f.time < 0.3).unwrap();
    let level = 0.6 * still.grains.iter().map(|g| g.at.z).fold(0.0, f64::max);
    let below = still.grains.iter().filter(|g| g.at.z < level);
    let volume: f64 = below
        .map(|g| s.kinds[0].shape.volume() * g.size.powi(3))
        .sum();
    let density = 2500.0 * volume / (4.0 * half * half * level);
    assert!((1300.0..1700.0).contains(&density), "{density}");
    let last = out.samples.last().unwrap();
    assert!(
        last.mass > 0.35 * out.samples[0].mass,
        "it must not run empty"
    );
    let measured = out.flow(0, 0.42, 0.8).unwrap();
    measured / (0.58 * density * G.sqrt() * ((wide - 1.4) * d).powf(2.5))
}

#[test]
fn a_hopper_runs_out_as_measured() {
    let part = flow(6.0, 14.0, 20.0);
    assert!((0.75..1.25).contains(&part), "{part} of the measured flow");
}

/// The power 5/2 shows in two holes.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "minutes")]
fn a_wider_hole_lets_out_as_much_more_as_measured() {
    let (narrow, wide) = (flow(6.0, 18.0, 34.0), flow(9.0, 24.0, 40.0));
    for part in [narrow, wide] {
        assert!((0.8..1.2).contains(&part), "{part} of the measured flow");
    }
    assert!((wide / narrow - 1.0).abs() < 0.12, "{wide} {narrow}");
}

/// The floor of a flat tray, to have `floor` used in the same way everywhere.
#[test]
fn a_closed_lid_holds() {
    let mut s = study(0.003, 2e6, rub(0.5, 0.5, 0.02));
    s.walls.push(floor(0.02, 0.0));
    let lo = DVec3::new(-0.02, -0.02, 0.0);
    s.walls.push(shaft(lo, DVec3::new(0.02, 0.02, 0.1)));
    let places = lattice(lo, DVec3::new(0.02, 0.02, 0.04), 0.0062);
    s.start = filled(&s, 0, &places, None, 0, 3);
    s.end = 0.4;
    let out = followed(&s, &Settings::default());
    assert_eq!(out.samples.last().unwrap().grains, s.start.len());
}
