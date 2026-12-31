// SPDX-License-Identifier: AGPL-3.0-or-later
//! A film around a ring that circles without turning, of any length.

use super::grid::{Gap, Grid};
use std::f64::consts::TAU;

const NODES: [usize; 2] = [72, 7];
/// In the very middle nothing moves; a little beside it all is as there.
const LEAST: f64 = 1e-3;

/// What such a film has of the stiffness and of the damping of a short one.
/// `long`: its length over its diameter; `reach`: how far the ring goes out
/// over the gap; `whole`: it is full all round, else torn where it would pull.
pub(crate) fn share_of_short(long: f64, reach: f64, whole: bool) -> [f64; 2] {
    let e = reach.max(LEAST);
    let [round, half] = NODES;
    // A radius, a gap and a speed of 1: only the shares are asked for.
    let grid = Grid {
        round,
        half,
        ds: TAU / round as f64,
        dz: long / (half - 1) as f64,
    };
    let angles: Vec<f64> = (0..round).map(|i| TAU * i as f64 / round as f64).collect();
    let high: Vec<f64> = angles.iter().map(|a| 1.0 - e * a.cos()).collect();
    let opens: Vec<f64> = angles.iter().map(|a| -e * a.sin()).collect();
    let gap = Gap {
        high: &high,
        opens: &opens,
        oil: 1.0,
        slides: 0.0,
    };
    let mut held = vec![None; round * half];
    (0..round).for_each(|i| held[i * half] = Some(0.0));
    let push = |turns: bool| {
        let mut out = [0.0; 2];
        for (at, p) in grid.full(&gap, &held, turns)?.into_iter().enumerate() {
            let p = if whole { p } else { p.max(0.0) };
            let (sin, cos) = angles[at / half].sin_cos();
            let own = p * grid.width(at % half);
            out[0] += own * cos;
            out[1] += own * sin;
        }
        Some(out)
    };
    let (Some(own), Some(short)) = (push(true), push(false)) else {
        return [1.0; 2];
    };
    // A full film has no stiffness.
    let share = |i: usize| match short[i].abs() > 1e-9 * short[1].abs() {
        true => own[i] / short[i],
        false => 1.0,
    };
    [share(0), share(1)]
}
