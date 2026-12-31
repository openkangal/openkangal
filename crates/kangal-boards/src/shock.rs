// SPDX-License-Identifier: AGPL-3.0-or-later
//! A blow on the frame of a board (docs/design/boards.md, "Shock"): its motion
//! in time, and the bow under each part against what its joints bear a few
//! times.

use crate::board::{Outline, Rect};
use crate::error::{bad, BoardError};
use crate::plate::Swings;
use crate::shaking::{bows, Bows, Style, G};
use kangal_response::{
    transient, Curve, Damping, Drive, Excitation, Frame, Interpolation, Modes, Quantity, Start,
    TimeSpan, Transient,
};
use std::f64::consts::PI;

/// What joints bear at a blow, over what they bear twenty million times: an
/// old rule for parts with leads.
pub const ONCE: f64 = 6.0;
/// Up to so many blows count as nothing below that.
pub const FEW: usize = 200;

/// Half a sine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// Its height, g.
    pub size: f64,
    /// How long it lasts, s.
    pub long: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Struck {
    /// mm.
    pub bow: f64,
    pub limit: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Blown {
    pub parts: Vec<Struck>,
    /// The largest height in the middle of each cell of the grid, mm.
    pub heights: Vec<f64>,
}

/// Straight pieces of a half sine: a peak is missed by a few parts in ten
/// thousand.
const PIECES: usize = 80;
/// The motion is followed for so many swings of the slowest motion after it.
const AFTER: f64 = 3.0;
/// The picture of the heights takes so many moments.
const MOMENTS: usize = 400;

/// The motions of a board of the frequencies `own` with their `forces`.
fn moved(
    own: &[f64],
    forces: &[f64],
    blow: &Blow,
    damping: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Transient, BoardError> {
    let above = |v: f64| v > 0.0 && v.is_finite();
    if !(above(blow.size) && above(blow.long) && own.iter().all(|f| above(*f))) {
        return Err(bad("the height or the length of the blow"));
    }
    let point = |i: usize| {
        let part = i as f64 / PIECES as f64;
        [part * blow.long, G * blow.size * (PI * part).sin()]
    };
    let mut points: Vec<[f64; 2]> = (0..PIECES).map(point).collect();
    points.push([blow.long, 0.0]);
    let modes = Modes::new(own, &Damping::of_ratio(damping))?;
    let slowest = own.iter().copied().fold(f64::INFINITY, f64::min);
    let end = blow.long + AFTER / slowest;
    // Four times as fine: here the peak itself is the answer.
    let step = (0.25 * TimeSpan::proposed(&modes, end).step).min(blow.long / 20.0);
    let excited = Excitation {
        forces: forces.to_vec(),
        drive: Drive::Base(Quantity::Acceleration),
        curve: Curve::new(points, Interpolation::Linear)?,
        phase: 0.0,
    };
    let span = TimeSpan { end, step };
    Ok(transient(&modes, &[excited], span, &Start::Rest, stopped)?)
}

/// What `parts` bear when `blow` hits the frame of a board that swings by
/// `swings` with the part `damping` of the critical damping.
pub fn struck(
    swings: &Swings,
    outline: &Outline,
    thickness: f64,
    parts: &[(Rect, Style)],
    blow: &Blow,
    damping: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Blown, BoardError> {
    let Bows { limits, of_modes } = bows(swings, outline, thickness, parts, damping)?;
    let own = &swings.frequencies;
    let moves = moved(own, &swings.forces, blow, damping, stopped)?;
    let count = own.len();
    let mut found = Vec::new();
    for (n, limit) in limits.iter().enumerate() {
        // Nothing of the frame itself in the last two.
        let mut one: Vec<f64> = of_modes.iter().map(|m| m[n]).collect();
        one.resize(moves.layout().count(), 0.0);
        let all = moves.history(&one, Quantity::Displacement, Frame::Relative)?;
        found.push(Struck {
            bow: kangal_field::largest(all.iter().map(|v| v.abs())),
            limit: ONCE * limit,
        });
    }
    let shapes: Vec<Vec<f64>> = (0..count).map(|k| swings.heights(k)).collect();
    let mut heights = vec![0.0; shapes.first().map_or(0, Vec::len)];
    let between = moves.times.len().div_ceil(MOMENTS).max(1);
    for i in (0..moves.times.len()).step_by(between) {
        if stopped() {
            return Err(BoardError::Stopped);
        }
        let weights = moves.weights(i, Quantity::Displacement, Frame::Relative);
        for (n, h) in heights.iter_mut().enumerate() {
            let now: f64 = shapes.iter().zip(&weights).map(|(s, w)| s[n] * w).sum();
            *h = kangal_field::larger(*h, now.abs());
        }
    }
    Ok(Blown {
        parts: found,
        heights,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn never() -> bool {
        false
    }

    /// 50 g for 11 ms on one motion of 150 Hz: the largest of the peaks inside
    /// the blow in closed form, and a run of small steps with damping.
    #[test]
    fn half_a_sine_on_one_motion() {
        let blow = Blow {
            size: 50.0,
            long: 0.011,
        };
        let largest = |damping: f64| {
            let r = moved(&[150.0], &[-1.0], &blow, damping, &never).unwrap();
            let mut one = vec![1.0];
            one.resize(r.layout().count(), 0.0);
            let all = r.history(&one, Quantity::Displacement, Frame::Relative);
            kangal_field::largest(all.unwrap().iter().map(|v| v.abs()))
        };
        let free = largest(1e-6);
        assert!((free / 0.787_27 - 1.0).abs() < 3e-3, "{free}");
        let slowed = largest(0.05);
        assert!((slowed / 0.747_12 - 1.0).abs() < 3e-3, "{slowed}");
    }

    #[test]
    fn a_blow_without_a_length_is_refused() {
        let none = Blow {
            size: 50.0,
            long: 0.0,
        };
        assert!(moved(&[150.0], &[-1.0], &none, 0.05, &never).is_err());
    }
}
