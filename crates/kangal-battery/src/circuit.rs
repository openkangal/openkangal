// SPDX-License-Identifier: AGPL-3.0-or-later
//! One cell through one step of time at a current that stays the same.
//!
//! The lagging parts follow `du/dt = (I R - u) / time`, whose solution at a
//! constant current is taken as it is. So a pulse is right for any step as
//! long as the resistances do not change in it. The heat is what the
//! resistances lose, with the loss in a lagging part summed over the step.

use crate::cell::{Cell, Unlike};

/// How a cell stands at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// From 0 to 1.
    pub charge: f64,
    /// The voltage over each lagging part, V.
    pub lagging: Vec<f64>,
    /// K.
    pub kelvin: f64,
}

/// What a cell answers in the step to come, as far as it does not depend on
/// the current: at its end the voltage is `source - resistance * current`.
#[derive(Clone, Debug)]
pub(crate) struct Answer {
    pub source: f64,
    pub resistance: f64,
    series: f64,
    /// Resistance and `exp(-step / time)` of each lagging part, and its time.
    lags: Vec<[f64; 3]>,
    /// The heat of the entropy for each A, W.
    turning: f64,
    /// Charge an A takes in the step.
    drawn: f64,
}

/// What came of a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Passed {
    /// J lost in the resistances.
    pub lost: f64,
    /// J the entropy gave (negative: took).
    pub turned: f64,
    /// J the lagging parts took up.
    pub held: f64,
}

impl Answer {
    pub fn of(cell: &Cell, unlike: Unlike, state: &State, step: f64) -> Answer {
        let at = |m: &crate::Map| m.at(state.charge, state.kelvin);
        let series = unlike.resistance * at(&cell.series);
        let lags: Vec<[f64; 3]> = (cell.lags.iter())
            .map(|l| {
                let time = at(&l.time);
                [
                    unlike.resistance * at(&l.resistance),
                    (-step / time).exp(),
                    time,
                ]
            })
            .collect();
        let drawn = step / (unlike.capacity * cell.coulombs());
        let left = state.lagging.iter().zip(&lags).map(|(u, l)| u * l[1]);
        let slow = lags.iter().map(|l| l[0] * (1.0 - l[1]));
        // The open voltage falls within the step: with it in the resistance
        // cells beside each other share evenly however long the step is.
        let falls = cell.open.slope(state.charge) * drawn;
        Answer {
            source: cell.open.at(state.charge) - left.sum::<f64>(),
            resistance: series + slow.sum::<f64>() + falls,
            series,
            turning: -state.kelvin * cell.entropy.at(state.charge),
            lags,
            drawn,
        }
    }

    /// Takes `state` through the step.
    pub fn pass(&self, state: &mut State, current: f64, step: f64) -> Passed {
        let mut lost = self.series * current * current * step;
        let mut held = 0.0;
        for (u, [r, left, time]) in state.lagging.iter_mut().zip(&self.lags) {
            let end = r * current;
            let off = *u - end;
            if *r > 0.0 {
                // The sum of u² / r over the step.
                let sum = end * end * step
                    + 2.0 * end * off * time * (1.0 - left)
                    + 0.5 * off * off * time * (1.0 - left * left);
                lost += sum / r;
            }
            let before = *u;
            *u = end + off * left;
            if *r > 0.0 {
                held += 0.5 * time / r * (*u * *u - before * before);
            }
        }
        state.charge -= self.drawn * current;
        Passed {
            lost,
            turned: self.turning * current * step,
            held,
        }
    }

    /// The voltage at the end of the step just passed.
    pub fn voltage(&self, cell: &Cell, state: &State, current: f64) -> f64 {
        cell.open.at(state.charge) - state.lagging.iter().sum::<f64>() - self.series * current
    }
}

impl State {
    pub fn rested(cell: &Cell, charge: f64, kelvin: f64) -> State {
        State {
            charge,
            lagging: vec![0.0; cell.lags.len()],
            kelvin,
        }
    }
}
