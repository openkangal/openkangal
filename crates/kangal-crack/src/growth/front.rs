// SPDX-License-Identifier: AGPL-3.0-or-later
//! Growth of a crack in a mesh (docs/design/cracks.md, "Growth in the
//! mesh"): each step solves the part with the crack as it is, moves every
//! place of the front outwards by its own share, and starts again from the
//! mesh without a crack. So the front takes the shape the part gives it, and
//! may break through a wall on the way. The crack stays in its plane, or
//! each place goes on where it is pulled most (docs/design/cracks.md,
//! "Turning").

use super::run::{End, Growing};
use crate::error::CrackError;
use crate::front::FrontPoint;
use crate::meshed::Contour;
use std::f64::consts::PI;

/// How the front is followed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steps {
    /// Times the part is solved at most.
    pub most: usize,
    /// How far the front moves in a step where it moves most, mm.
    pub far: f64,
    /// Whether it may leave its plane.
    pub turns: bool,
}

/// Radians: a crack that wants to turn by more than this is not followed in
/// its plane, for it would not stay there.
const FLAT: f64 = 10.0 * PI / 180.0;
/// Where one may turn, a sharper turn than this means that its front was not
/// read well.
const SHARP: f64 = 75.0 * PI / 180.0;
/// Places with less than this part of the largest K do not say where it goes.
const PULLED: f64 = 0.5;

/// The angles at which the places of a front go on: each with its neighbours,
/// for single ones scatter. The places of one line follow each other by their
/// way; a new line begins at 0.
fn angles(points: &[FrontPoint]) -> Vec<f64> {
    let mut out: Vec<f64> = points.iter().map(FrontPoint::turns).collect();
    let begins = |i: usize| i == 0 || i >= points.len() || points[i].way <= points[i - 1].way;
    for _ in 0..2 {
        let was = out.clone();
        for i in 0..points.len() {
            let before = if begins(i) { was[i] } else { was[i - 1] };
            let after = if begins(i + 1) { was[i] } else { was[i + 1] };
            out[i] = 0.25 * before + 0.5 * was[i] + 0.25 * after;
        }
    }
    out
}

/// The crack after so many repeats.
#[derive(Clone, Debug, PartialEq)]
pub struct Grown {
    pub repeats: f64,
    pub contour: Contour,
    /// How far the front has moved where it moved most, mm.
    pub moved: f64,
    /// The largest K of all modes as one under the load of the case.
    pub largest: f64,
    pub points: Vec<FrontPoint>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GrownHistory {
    pub steps: Vec<Grown>,
    pub end: End,
}

impl GrownHistory {
    /// The repeats until it breaks; none: it does not, or was not followed
    /// so far.
    pub fn life(&self) -> Option<f64> {
        let last = self.steps.last()?;
        (self.end == End::Breaks).then_some(last.repeats)
    }
}

/// The mean of `1 / rate` over a step whose rate rises evenly on a
/// logarithmic scale.
fn slowness(from: f64, to: f64) -> f64 {
    let (a, b) = (1.0 / from, 1.0 / to);
    let ratio = (a / b).ln();
    match ratio.abs() < 1e-6 {
        true => 0.5 * (a + b),
        false => (a - b) / ratio,
    }
}

/// Follows the crack inside `contour`. `solve` gives its front under the load
/// of the case, all lines together; `holds` tells whether the part stands
/// this K under so many times that load.
pub fn follow<E: From<CrackError>>(
    contour: Contour,
    growing: &Growing,
    steps: Steps,
    poisson: f64,
    holds: &dyn Fn(f64) -> bool,
    solve: &mut dyn FnMut(&Contour) -> Result<Vec<FrontPoint>, E>,
) -> Result<GrownHistory, E> {
    growing.check()?;
    if !(steps.far > 0.0 && steps.far.is_finite()) {
        return Err(CrackError::Input("the step of the growth").into());
    }
    let most = growing.most();
    let mut out = GrownHistory {
        steps: Vec::new(),
        end: End::TooLong,
    };
    // Repeats and way at the start of the step, and the rate there.
    let (mut repeats, mut moved) = (0.0, 0.0);
    let mut before: Option<f64> = None;
    let mut contour = contour;
    for _ in 0..steps.most.max(1) {
        let points = solve(&contour)?;
        let turns = angles(&points);
        let k = |(p, turn): (&FrontPoint, &f64)| match steps.turns {
            true => p.on_kink(*turn, poisson),
            false => p.as_one(poisson),
        };
        let ks: Vec<f64> = points.iter().zip(&turns).map(k).collect();
        let rates: Vec<f64> = ks.iter().map(|k| growing.rate(*k)).collect();
        let fastest = rates.iter().copied().fold(0.0, kangal_field::larger);
        let largest = ks.iter().copied().fold(0.0, kangal_field::larger);
        if (fastest + largest).is_nan() {
            return Err(CrackError::NoNumber.into());
        }
        if let Some(rate) = before {
            // An endless rate at the end takes no time.
            let last = if fastest > 0.0 { fastest } else { rate };
            repeats += steps.far * slowness(rate, last.min(1e6 * rate));
            moved += steps.far;
        }
        out.steps.push(Grown {
            repeats,
            contour: contour.clone(),
            moved,
            largest,
            points,
        });
        if !holds(most * largest) {
            out.end = End::Breaks;
            return Ok(out);
        }
        if fastest <= 0.0 {
            out.end = End::Rests;
            return Ok(out);
        }
        if growing.until.is_some_and(|n| repeats >= n) {
            out.end = End::Lasts;
            return Ok(out);
        }
        let pulled = ks.iter().zip(&turns).filter(|p| *p.0 > PULLED * largest);
        let sharpest = pulled.map(|p| p.1.abs()).fold(0.0, kangal_field::larger);
        if sharpest > if steps.turns { SHARP } else { FLAT } {
            out.end = End::Turns;
            return Ok(out);
        }
        let share = |rate: f64| match rate.is_infinite() {
            true => 1.0,
            false => rate / fastest,
        };
        let shares: Vec<f64> = rates.iter().map(|r| steps.far * share(*r)).collect();
        let points = &out.steps[out.steps.len() - 1].points;
        let along: Vec<f64> = points.iter().map(|p| p.along).collect();
        contour = match steps.turns {
            true => contour.turned(&along, &shares, &turns)?,
            false => contour.grown(&along, &shares)?,
        };
        before = Some(fastest);
    }
    Ok(out)
}
