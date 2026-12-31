// SPDX-License-Identifier: AGPL-3.0-or-later
//! The slope of a heap, against Y. C. Zhou, B. H. Xu, A. B. Yu, P. Zulli, An
//! experimental and numerical study of the angle of repose of coarse
//! spheres, Powder Technology 125 (2002):
//!
//! angle = 68.61 µs^0.27 µsw^0.22 µr^0.06 µrw^0.12 d^-0.2
//!
//! in degrees, for sliding friction between grains and with the wall (w), the
//! same of rolling and the diameter. The formula was read in later papers
//! that cite it; that rolling friction and diameter are in mm there is still
//! to be checked in the paper itself, so the test asks for the trend and for
//! a value near it only.

use crate::parts::{followed, lattice, quad, rub, shaft, study};
use glam::DVec3;
use kangal_particles::grains::{filled, Frame, Settings};

const D: f64 = 0.005;

fn told(friction: f64, rolling: f64) -> f64 {
    let d = D * 1e3;
    let rolling = rolling * 0.5 * d;
    68.61 * friction.powf(0.49) * rolling.powf(0.18) * d.powf(-0.2)
}

/// Of the surface from the wall at x = 0 down to the edge, in degrees: the
/// highest grain of each slice, the first and the last slices left out.
fn slope(frame: &Frame, long: f64) -> f64 {
    let slices = (long / (1.5 * D)) as usize;
    let mut top = vec![0.0f64; slices];
    for g in &frame.grains {
        let i = (g.at.x / long * slices as f64) as usize;
        if g.at.z > 0.0 && g.at.x > 0.0 && i < slices {
            top[i] = top[i].max(g.at.z);
        }
    }
    let used = &top[1..slices - 1];
    let n = used.len() as f64;
    let (mx, my) = ((n - 1.0) / 2.0, used.iter().sum::<f64>() / n);
    let both: f64 = used
        .iter()
        .enumerate()
        .map(|(i, z)| (i as f64 - mx) * (z - my))
        .sum();
    let own: f64 = (0..used.len()).map(|i| (i as f64 - mx).powi(2)).sum();
    (-both / own * slices as f64 / long).atan().to_degrees()
}

/// Grains in a box four of them deep, whose side at the far end is taken away:
/// they run off the edge until the rest stands as a slope.
fn heap(friction: f64, rolling: f64) -> f64 {
    let (long, deep, high) = (20.0 * D, 6.0 * D, 14.0 * D);
    let at = |x: f64, y: f64, z: f64| DVec3::new(x * long, y * deep, z * 2.0 * high);
    let mut s = study(0.5 * D, 2e6, rub(0.4, friction, rolling));
    s.kinds[0].sizes = [0.95, 1.05];
    s.walls = vec![
        quad(
            "bottom",
            [
                at(0.0, 0.0, 0.0),
                at(1.0, 0.0, 0.0),
                at(1.0, 1.0, 0.0),
                at(0.0, 1.0, 0.0),
            ],
        ),
        quad(
            "end",
            [
                at(0.0, 0.0, 0.0),
                at(0.0, 1.0, 0.0),
                at(0.0, 1.0, 1.0),
                at(0.0, 0.0, 1.0),
            ],
        ),
        quad(
            "gate",
            [
                at(1.0, 0.0, 0.0),
                at(1.0, 1.0, 0.0),
                at(1.0, 1.0, 1.0),
                at(1.0, 0.0, 1.0),
            ],
        ),
    ];
    s.walls[2].gone = Some(0.25);
    // Sides without friction carry nothing of the heap.
    s.stuffs.push(s.stuffs[0].clone());
    let smooth = rub(0.4, 0.0, 0.0);
    s.rubs = vec![vec![s.rubs[0][0], smooth], vec![smooth, smooth]];
    let mut sides = shaft(at(-1.0, 0.0, 0.0), at(2.0, 1.0, 1.0));
    sides.stuff = 1;
    s.walls.push(sides);
    let places = lattice(DVec3::ZERO, DVec3::new(long, deep, high), 1.06 * D);
    s.start = filled(&s, 0, &places, None, 0, 8);
    s.room.lo.z = -0.03;
    s.end = 2.0;
    let out = followed(&s, &Settings::default());
    slope(out.frames.last().unwrap(), long)
}

#[test]
fn a_heap_stands_at_the_measured_slope() {
    let (friction, rolling) = (0.4, 0.03);
    let own = heap(friction, rolling);
    let want = told(friction, rolling);
    assert!((own / want - 1.0).abs() < 0.3, "{own} for {want} degrees");
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "a minute")]
fn more_friction_makes_a_steeper_heap() {
    let slopes = [heap(0.1, 0.01), heap(0.4, 0.03), heap(0.6, 0.15)];
    assert!(
        slopes[0] + 2.0 < slopes[1] && slopes[1] + 2.0 < slopes[2],
        "{slopes:?}"
    );
}
