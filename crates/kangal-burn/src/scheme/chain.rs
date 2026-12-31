// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stirred vessels that feed each other: a quick stand-in for a chamber, with a hot pocket
//! that holds the flame, a zone behind it and one in which more air comes in.

use super::vessel::{enthalpy, Inflow, Lot};
use super::Scheme;
use crate::solve::solve;
use crate::BurnError;

/// Rounds until all vessels agree.
pub const MOST_ROUNDS: usize = 50;
/// They do when none changes by more, K and of all the gas.
const WARMTH: f64 = 0.1;
const AMOUNT: f64 = 1e-6;

/// What comes into a vessel from outside.
#[derive(Clone, Debug, PartialEq)]
pub struct Entering {
    /// kg/s
    pub flow: f64,
    /// mol of each gas in a kilogram.
    pub mol: Vec<f64>,
    /// J/kg
    pub enthalpy: f64,
}

/// The vessels, by their places.
#[derive(Clone, Debug, PartialEq)]
pub struct Vessels {
    /// The mean stay in each, s.
    pub stay: Vec<f64>,
    pub enters: Vec<Vec<Entering>>,
    /// Of what leaves vessel `i`, the part that goes on into vessel `j`: `passes[i][j]`. The
    /// rest leaves for good.
    pub passes: Vec<Vec<f64>>,
}

impl Vessels {
    /// kg/s through each.
    pub fn flows(&self) -> Result<Vec<f64>, BurnError> {
        let count = self.stay.len();
        let good = |v: &f64| (0.0..=1.0).contains(v);
        let fits = self.enters.len() == count
            && self.passes.len() == count
            && self.passes.iter().all(|p| {
                p.len() == count && p.iter().all(good) && p.iter().sum::<f64>() <= 1.0 + 1e-9
            });
        if !fits || count == 0 {
            return Err(BurnError::BadInput("the ways between the vessels"));
        }
        let row = |i: usize| -> Vec<f64> {
            let own = (0..count).map(|j| f64::from(u8::from(i == j)) - self.passes[j][i]);
            own.chain([self.enters[i].iter().map(|e| e.flow).sum()])
                .collect()
        };
        let flows = solve((0..count).map(row).collect());
        flows
            .filter(|all| all.iter().all(|m| *m > 0.0))
            .ok_or(BurnError::BadInput("the ways between the vessels"))
    }

    /// Does anything go to a vessel before the one it leaves, or to itself?
    fn turns_back(&self) -> bool {
        let back = |(i, p): (usize, &Vec<f64>)| p.iter().take(i + 1).any(|v| *v > 0.0);
        self.passes.iter().enumerate().any(back)
    }
}

/// What each vessel comes to; `start`: what they hold first, burning.
pub fn in_a_row(
    scheme: &Scheme,
    vessels: &Vessels,
    pressure: f64,
    start: &Lot,
    go: &dyn Fn() -> bool,
) -> Result<Vec<Lot>, BurnError> {
    let flows = vessels.flows()?;
    let count = flows.len();
    let eased = vessels.turns_back();
    let mut now = vec![start.clone(); count];
    for round in 0..MOST_ROUNDS {
        let mut off = [0.0f64; 2];
        for i in 0..count {
            let mut mol = vec![0.0; scheme.gases.len()];
            let mut heat = 0.0;
            let mut add = |flow: f64, own: &[f64], enthalpy: f64| {
                let part = flow / flows[i];
                mol.iter_mut().zip(own).for_each(|(a, b)| *a += part * b);
                heat += part * enthalpy;
            };
            for e in &vessels.enters[i] {
                add(e.flow, &e.mol, e.enthalpy);
            }
            for (j, lot) in now.iter().enumerate() {
                let part = vessels.passes[j][i];
                if part > 0.0 {
                    let own = enthalpy(scheme, &lot.mol, lot.temperature);
                    add(part * flows[j], &lot.mol, own);
                }
            }
            let enters = Inflow {
                mol,
                enthalpy: heat,
                stay: vessels.stay[i],
            };
            let mut next = scheme.stirs(&now[i], &enters, pressure, go)?;
            if eased && round > 0 {
                next.temperature = 0.5 * (next.temperature + now[i].temperature);
                let both = next.mol.iter_mut().zip(&now[i].mol);
                both.for_each(|(a, b)| *a = 0.5 * (*a + b));
            }
            let all = next.amount();
            let apart = next.mol.iter().zip(&now[i].mol).map(|(a, b)| (a - b).abs());
            let moved = apart.fold(0.0, kangal_field::larger) / all;
            off[0] = kangal_field::larger(off[0], (next.temperature - now[i].temperature).abs());
            off[1] = kangal_field::larger(off[1], moved);
            now[i] = next;
        }
        if (!eased && round == 0) || (off[0] < WARMTH && off[1] < AMOUNT) {
            return Ok(now);
        }
    }
    Err(BurnError::NotSettled)
}
