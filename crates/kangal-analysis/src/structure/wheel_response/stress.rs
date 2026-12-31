// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stresses that swing, `re cos(w t) - im sin(w t)`, on top of those that
//! stand.

use super::super::by_place::laws;
use super::super::Structure;
use crate::compute::{solve_error, unloaded};
use crate::{AnalysisError, Meshed, Watch};
use glam::DVec3;
use std::sync::Arc;

/// The stresses of a motion with the two parts `moved`, averaged at the
/// nodes, MPa.
pub(super) fn of_motion(
    structure: &Structure,
    meshed: &Meshed,
    moved: &[Vec<DVec3>; 2],
    watch: &Watch,
) -> Result<[Vec<[f64; 6]>; 2], AnalysisError> {
    let mut problem = unloaded(structure.bodies[0].material);
    let law = laws(structure, &[meshed])?.swap_remove(0);
    problem.placed = law.map(|law| Arc::new(law.unstrained()));
    let one = |u: &Vec<DVec3>| {
        let displacement: Vec<f64> = u.iter().flat_map(|d| d.to_array()).collect();
        let solution = kangal_fe::Solution {
            reaction: vec![0.0; displacement.len()],
            displacement,
        };
        let found = kangal_fe::recover_with(&meshed.mesh, &problem, &solution, &watch.stopped);
        found.map(|s| s.nodal).map_err(solve_error)
    };
    let [re, im] = moved;
    Ok([one(re)?, one(im)?])
}

/// The stress that stands at the speed between two computed ones: it grows
/// with the square of the speed.
pub(super) fn between(
    [low, high]: [&Vec<[f64; 6]>; 2],
    [slow, fast]: [f64; 2],
    speed: f64,
) -> Vec<[f64; 6]> {
    let part = (speed * speed - slow * slow) / (fast * fast - slow * slow);
    let mix = |(a, b): (&[f64; 6], &[f64; 6])| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part);
    low.iter().zip(high).map(mix).collect()
}

/// `a` and `b` of the form whose square is the von Mises stress.
fn along(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    let direct = a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
        - 0.5 * (a[0] * b[1] + a[1] * b[0])
        - 0.5 * (a[1] * b[2] + a[2] * b[1])
        - 0.5 * (a[2] * b[0] + a[0] * b[2]);
    direct + 3.0 * (a[3] * b[3] + a[4] * b[4] + a[5] * b[5])
}

/// The largest von Mises stress of the swinging part at each node over a
/// swing, MPa.
pub fn amplitudes([re, im]: &[Vec<[f64; 6]>; 2]) -> Vec<f64> {
    let one = |(a, b): (&[f64; 6], &[f64; 6])| {
        // |a cos - b sin|²: the larger end of [[aa, -ab], [-ab, bb]].
        let (aa, bb, ab) = (along(a, a), along(b, b), along(a, b));
        let away = (0.5 * (aa - bb)).hypot(ab);
        (0.5 * (aa + bb) + away).max(0.0).sqrt()
    };
    re.iter().zip(im).map(one).collect()
}

/// The von Mises stress of what stands, below zero where it presses more than
/// it pulls (the sum of the direct stresses is negative).
pub fn signed_means(standing: &[[f64; 6]]) -> Vec<f64> {
    let one = |s: &[f64; 6]| {
        let sum = s[0] + s[1] + s[2];
        along(s, s).max(0.0).sqrt().copysign(sum)
    };
    standing.iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swinging_stress_is_as_high_as_at_its_worst_moment() {
        // Pull along x now and shear a quarter later.
        let re = [100.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let im = [30.0, 0.0, 0.0, 0.0, 0.0, 80.0];
        let got = amplitudes(&[vec![re], vec![im]])[0];
        let at = |t: f64| {
            let s: [f64; 6] = std::array::from_fn(|i| re[i] * t.cos() - im[i] * t.sin());
            kangal_post::von_mises(&s)
        };
        let want = (0..20_000)
            .map(|i| at(i as f64 * 1e-3 / std::f64::consts::PI))
            .fold(0.0, kangal_field::larger);
        assert!((got / want - 1.0).abs() < 1e-6, "{got} {want}");
        assert_eq!(
            signed_means(&[[-50.0, 0.0, 0.0, 0.0, 0.0, 0.0]])[0].round(),
            -50.0
        );
    }

    #[test]
    fn what_stands_grows_with_the_square_of_the_speed() {
        let [low, high] = [1.0, 4.0].map(|s| vec![[s; 6]]);
        let got = between([&low, &high], [1.0, 2.0], 1.5);
        assert!((got[0][3] - 2.25).abs() < 1e-14);
    }
}
