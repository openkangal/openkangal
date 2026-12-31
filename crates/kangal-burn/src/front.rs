// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flat flame that runs into fuel and air at rest: how fast, how thick, and what it
//! looks like inside. Gas streams through a flame that stands still; the stream for
//! which it does is part of the solution. After the equations of R. J. Kee, J. F.
//! Grcar, M. D. Smooke and J. A. Miller, "A Fortran Program for Modeling Steady
//! Laminar One-Dimensional Premixed Flames", Sandia report SAND85-8240, 1985.

mod equations;
mod newton;
mod places;
pub(crate) mod travel;

use crate::fuel::burnt_wholly;
use crate::rates::Steps;
use crate::{BurnError, Feed};
use equations::Equations;
use travel::travelling;

/// A flat flame.
#[derive(Clone, Debug, PartialEq)]
pub struct Front {
    /// Into the gas at rest, m/s.
    pub speed: f64,
    /// The rise of temperature over its steepest slope, m.
    pub thickness: f64,
    /// Of the burnt gas behind it, K.
    pub behind: f64,
    pub course: Vec<FrontPoint>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrontPoint {
    /// From the place of the steepest slope, m.
    pub at: f64,
    /// K
    pub temperature: f64,
    /// Shares of the mass.
    pub fuel: f64,
    pub oxygen: f64,
    pub carbon_monoxide: f64,
}

/// Rounds of finer places.
const FINER: usize = 14;

/// The flat flame of a mixture, by the rates of [`travelling`].
pub fn front(feed: &Feed, pressure: f64, steps: Steps) -> Result<Front, BurnError> {
    feed.check()?;
    if !(pressure > 0.0 && pressure.is_finite()) {
        return Err(BurnError::BadInput("the pressure"));
    }
    let reactions = travelling(feed.fuel, steps, 1.0 / feed.air_ratio).ok_or(BurnError::NoRates)?;
    let fed = feed.mixture();
    let cold = feed.mixed_temperature()?;
    let burnt = burnt_wholly(&fed);
    let hot = burnt.temperature(fed.enthalpy(cold))?;
    let mut of = Equations::new(feed.fuel, fed, cold, pressure, reactions);
    let mut at = places::first(pressure);
    let mut state = of.guess(&at, &burnt, hot);
    for _ in 0..FINER {
        of.stand(&at, &state);
        newton::settle(&of, &at, &mut state)?;
        of.is_near();
        match places::finer(&at, &state, &of) {
            Some((more, there)) => (at, state) = (more, there),
            None => return Ok(told(&of, &at, &state)),
        }
    }
    Ok(told(&of, &at, &state))
}

fn told(of: &Equations, at: &[f64], state: &[Vec<f64>]) -> Front {
    let slope = |i: usize| (state[i + 1][0] - state[i][0]) / (at[i + 1] - at[i]);
    let steepest = (0..at.len() - 1)
        .max_by(|a, b| slope(*a).total_cmp(&slope(*b)))
        .unwrap_or(0);
    let zero = 0.5 * (at[steepest] + at[steepest + 1]);
    let behind = state[state.len() - 1][0];
    Front {
        speed: of.speed(&state[0]),
        thickness: (behind - state[0][0]) / slope(steepest),
        behind,
        course: (at.iter().zip(state))
            .map(|(x, s)| of.point(x - zero, s))
            .collect(),
    }
}
