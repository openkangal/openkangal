// SPDX-License-Identifier: AGPL-3.0-or-later
//! Water that runs along the floor of a tank, and that swings in one.

use crate::parts::{followed, lattice, tank, water, G};
use glam::DVec3;
use kangal_particles::liquid::Settings;
use std::f64::consts::PI;

/// J. C. Martin, W. J. Moyce, An experimental study of the collapse of liquid
/// columns on a rigid horizontal plane, Phil. Trans. R. Soc. A 244 (1952),
/// table 2: a column twice as high as wide, the place of the front by the
/// width and the time by √(a / 2g), the means for a = 2.25 in.
const FRONT: [[f64; 2]; 9] = [
    [1.44, 1.19],
    [1.67, 1.43],
    [1.89, 1.64],
    [2.33, 2.01],
    [2.78, 2.38],
    [3.22, 2.72],
    [3.44, 2.91],
    [3.67, 3.04],
    [4.11, 3.37],
];

/// The front runs as fast as measured. It sets off earlier: in the experiment a
/// sheet was drawn away first, and every such computation is ahead by about
/// the same time.
#[test]
fn a_column_that_collapses_runs_as_fast_as_measured() {
    let (a, dx) = (0.1, 0.1 / 12.0);
    let size = DVec3::new(0.6, 5.0 * dx, 0.3);
    let mut s = water(dx, DVec3::new(a, size.y, 2.0 * a), tank(size));
    let unit = (a / (2.0 * G)).sqrt();
    s.end = 3.6 * unit;
    let settings = Settings {
        frames: 400,
        ..Settings::default()
    };
    let out = followed(&s, &settings);
    let front = |f: &kangal_particles::liquid::Frame| {
        let low = f.parcels.iter().filter(|p| p.at.z < 2.5 * dx);
        let mut all: Vec<f64> = low.map(|p| p.at.x).collect();
        all.sort_by(|a, b| b.total_cmp(a));
        // Not by a single one that flies ahead.
        (all[4] + 0.5 * dx) / a
    };
    let at = |place: f64| {
        let f = out.frames.iter().find(|f| front(f) >= place).unwrap();
        f.time / unit
    };
    let ahead: Vec<f64> = FRONT.iter().map(|[z, t]| t - at(*z)).collect();
    assert!(ahead.iter().all(|t| (-0.05..0.45).contains(t)), "{ahead:?}");
    let first = FRONT[0];
    let last = FRONT[FRONT.len() - 1];
    let speed = (at(last[0]) - at(first[0])) / (last[1] - first[1]);
    assert!((speed - 1.0).abs() < 0.08, "{speed} of the measured time");
}

/// Water that stands higher at one end swings at √(g k tanh(k h)), k = π / L.
#[test]
fn water_swings_in_a_tank_at_its_own_time() {
    let (long, high, dx) = (0.5, 0.25, 0.5 / 30.0);
    let size = DVec3::new(long, 5.0 * dx, 0.5);
    let mut s = water(dx, DVec3::ZERO, tank(size));
    let top = |x: f64| high + 0.04 * (PI * x / long).cos();
    let all = lattice(DVec3::new(long, size.y, 0.3), dx);
    s.start = all.into_iter().filter(|p| p.z < top(p.x)).collect();
    let k = PI / long;
    let time = 2.0 * PI / (G * k * (k * high).tanh()).sqrt();
    s.end = 1.9 * time;
    let out = followed(
        &s,
        &Settings {
            samples: 400,
            ..Settings::default()
        },
    );
    let beside: Vec<[f64; 2]> = out
        .samples
        .iter()
        .map(|p| [p.time, p.centre.x - 0.5 * long])
        .collect();
    let mut passes = Vec::new();
    for w in beside.windows(2) {
        let ([t0, a], [t1, b]) = (w[0], w[1]);
        if a * b < 0.0 {
            passes.push(t0 + (t1 - t0) * a / (a - b));
        }
    }
    assert!(passes.len() >= 4, "{passes:?}");
    let swing = 2.0 * (passes[3] - passes[0]) / 3.0;
    assert!((swing / time - 1.0).abs() < 0.05, "{swing} for {time}");
    // It is damped, but not away.
    let far = |from: f64| {
        let own = beside
            .iter()
            .filter(|p| p[0] >= from * time && p[0] < (from + 0.5) * time);
        own.map(|p| p[1].abs()).fold(0.0, f64::max)
    };
    assert!(far(1.3) < far(0.0) && far(1.3) > 0.4 * far(0.0));
}
