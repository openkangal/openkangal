// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the heat leaves the cells. A cell has one temperature, that of its
//! middle; its surface is cooler by the heat that leaves times its inner
//! resistance.

use crate::cell::Cell;
use crate::error::BatteryError;

/// A liquid or gas that passes cells one after the other and gets warmer.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    /// The numbers of its cells in the order it meets them.
    pub cells: Vec<usize>,
    /// The heat that warms what passes in a second by 1 K, W/K; `None`: so
    /// much passes that it stays as cold as it came.
    pub carries: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cooling {
    /// From the surface of each cell to what cools it, W/K; 0: nothing does.
    pub to_coolant: Vec<f64>,
    /// K, as it comes in.
    pub coolant: f64,
    /// Every cell that is cooled is in one of them.
    pub streams: Vec<Stream>,
    /// Heat from cell to cell: two numbers and W/K between their surfaces.
    pub between: Vec<(usize, usize, f64)>,
}

impl Cooling {
    /// Every one of `count` cells by the same `film`, W/K, at `coolant`.
    pub fn even(count: usize, film: f64, coolant: f64) -> Cooling {
        Cooling {
            to_coolant: vec![film; count],
            coolant,
            streams: vec![Stream {
                cells: (0..count).collect(),
                carries: None,
            }],
            between: Vec::new(),
        }
    }

    pub(crate) fn check(&self, count: usize) -> Result<(), BatteryError> {
        let not_below = |v: f64| v.is_finite() && v >= 0.0;
        let mut met = vec![0; count];
        for c in self.streams.iter().flat_map(|s| &s.cells) {
            match met.get_mut(*c) {
                Some(m) => *m += 1,
                None => return BatteryError::input("a stream passes a cell that is not there"),
            }
        }
        let cooled = self
            .to_coolant
            .iter()
            .zip(&met)
            .all(|(g, m)| *m == 1 || (*g == 0.0 && *m == 0));
        let good = self.to_coolant.len() == count
            && cooled
            && self.to_coolant.iter().all(|g| not_below(*g))
            && self.coolant > 0.0
            && self.coolant.is_finite()
            && (self.streams.iter()).all(|s| s.carries.is_none_or(|w| w > 0.0 && w.is_finite()))
            && (self.between.iter())
                .all(|(a, b, g)| a != b && *a < count && *b < count && not_below(*g));
        match good {
            true => Ok(()),
            false => BatteryError::input(
                "every cooled cell must be passed by one stream, and no heat may flow by a number \
                 below zero",
            ),
        }
    }

    /// Takes `kelvin` through `step` with the heat `made`, W, in each cell.
    /// Gives the heat that went to the coolant from each, J.
    pub(crate) fn pass(
        &self,
        cell: &Cell,
        kelvin: &mut [f64],
        made: &[f64],
        step: f64,
    ) -> Vec<f64> {
        let film = |g: f64| {
            if g > 0.0 {
                1.0 / (cell.inside + 1.0 / g)
            } else {
                0.0
            }
        };
        let own: Vec<f64> = self.to_coolant.iter().map(|g| film(*g)).collect();
        let pairs: Vec<(usize, usize, f64)> = (self.between.iter())
            .filter(|p| p.2 > 0.0)
            .map(|&(a, b, g)| (a, b, 1.0 / (2.0 * cell.inside + 1.0 / g)))
            .collect();
        let start = kelvin.to_vec();
        let holds = cell.heat_capacity / step;
        let mut to = vec![0.0; kelvin.len()];
        // The mean of the two ends of the step drives the heat. Each round
        // takes the newest temperatures; the cell's own part stands on the
        // left, so it settles for every step.
        for _ in 0..200 {
            let mean: Vec<f64> = (start.iter().zip(kelvin.iter()))
                .map(|(a, b)| 0.5 * (a + b))
                .collect();
            // What each cell gives: `take * (mean - around)`.
            let mut take = own.clone();
            let mut around = vec![self.coolant; kelvin.len()];
            for s in &self.streams {
                let Some(carries) = s.carries else { continue };
                let mut fluid = self.coolant;
                for &c in &s.cells {
                    take[c] = carries * (1.0 - (-own[c] / carries).exp());
                    around[c] = fluid;
                    fluid += take[c] * (mean[c] - fluid) / carries;
                }
            }
            let mut pulls = take.clone();
            let mut gets: Vec<f64> = (made.iter().zip(&take).zip(&around))
                .map(|((q, g), t)| q + g * t)
                .collect();
            for &(a, b, g) in &pairs {
                pulls[a] += g;
                pulls[b] += g;
                gets[a] += g * mean[b];
                gets[b] += g * mean[a];
            }
            let mut moved = 0.0f64;
            for c in 0..kelvin.len() {
                let next = (gets[c] - 0.5 * pulls[c] * start[c] + holds * start[c])
                    / (holds + 0.5 * pulls[c]);
                moved = kangal_field::larger(moved, (next - kelvin[c]).abs());
                kelvin[c] = next;
                to[c] = step * take[c] * (0.5 * (start[c] + next) - around[c]);
            }
            if moved < 1e-9 {
                break;
            }
        }
        to
    }

    /// The surface of a cell whose middle is at `kelvin` and that gives `heat`, W.
    pub(crate) fn surface(cell: &Cell, kelvin: f64, heat: f64) -> f64 {
        kelvin - cell.inside * heat
    }
}
