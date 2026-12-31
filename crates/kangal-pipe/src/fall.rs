// SPDX-License-Identifier: AGPL-3.0-or-later
//! A run that falls so that it empties itself. Fall is the drop over the
//! LEVEL length, not over the sloping one.

use glam::DVec3;

/// A leg that rises or falls by less than this part of its length is level.
const LEVEL: f64 = 1e-3;

/// The points of a run whose level legs fall by `fall` (0.01: 1 %) towards
/// `down`, from the first point on. Legs that are not level keep their own
/// height, so what comes behind goes down with them.
pub fn falling(points: &[DVec3], down: DVec3, fall: f64) -> Vec<DVec3> {
    let down = down.normalize_or_zero();
    let mut dropped = 0.0;
    let mut out: Vec<DVec3> = points.first().copied().into_iter().collect();
    for w in points.windows(2) {
        let leg = w[1] - w[0];
        let drop = leg.dot(down);
        if drop.abs() <= LEVEL * leg.length() {
            dropped += fall * (leg - drop * down).length() - drop;
        }
        out.push(w[1] + dropped * down);
    }
    out
}

/// The elbow of those that are there, as angles, whose turn is nearest to
/// `turn`, and how far off it is.
pub fn nearest_elbow(turn: f64, there: &[f64]) -> Option<(f64, f64)> {
    let off = there.iter().map(|a| (*a, (turn - a).abs()));
    off.min_by(|a, b| a.1.total_cmp(&b.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    /// Level corner of 90 degrees, then straight down.
    #[test]
    fn corners_of_a_run_that_falls() {
        let level = [
            DVec3::ZERO,
            DVec3::new(1000.0, 0.0, 0.0),
            DVec3::new(1000.0, 600.0, 0.0),
            DVec3::new(1000.0, 600.0, -800.0),
        ];
        for (fall, plan, to_down) in [
            (0.01, 89.9943, 89.4271),
            (0.02, 89.9771, 88.8542),
            (0.05, 89.8571, 87.1376),
        ] {
            let p = falling(&level, -DVec3::Z, fall);
            let way = |i: usize| p[i + 1] - p[i];
            let turn = |i: usize| way(i).angle_between(way(i + 1)).to_degrees();
            assert!((turn(0) - plan).abs() < 1e-4);
            assert!((turn(1) - to_down).abs() < 1e-4);
            assert!((p[2].z + fall * 1600.0).abs() < 1e-9);
            // The leg down keeps its length.
            assert!((way(2).length() - 800.0).abs() < 1e-9);
        }
    }

    #[test]
    fn the_nearest_elbow() {
        let there = [45f64.to_radians(), FRAC_PI_2];
        let (elbow, off) = nearest_elbow(88f64.to_radians(), &there).unwrap();
        assert_eq!(elbow, FRAC_PI_2);
        assert!((off.to_degrees() - 2.0).abs() < 1e-9);
        assert_eq!(nearest_elbow(1.0, &[]), None);
    }
}
