// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light that a gas gives off and takes up again, by its mean over all directions (the method
//! of spherical harmonics in its first order: M. F. Modest, "Radiative Heat Transfer";
//! T. A. Brunner, "Forms of approximate radiation transport", Sandia, 2002). The gas is grey
//! and does not scatter. Good for gas in which light does not get far; up to 15 % off where
//! hot gas that is nearly clear lies before cold walls.

use super::SIGMA;
use crate::linear::Goal;
use crate::scheme::{Carried, Cells, Edge, Means, Pace, Transport};

/// Air is clear; the equation wants something to work on, 1/m.
const CLEAREST: f64 = 1e-2;

pub(crate) struct Light {
    /// Light from all sides together, W/m².
    field: Carried,
    /// W/m² into the gas at each piece of the boundary.
    pub entering: Vec<f64>,
}

/// What a black body of this temperature, K, gives to all sides, W/m².
fn gives(t: f64) -> f64 {
    4.0 * SIGMA * t.powi(4)
}

/// Of the difference between what a wall that takes up the part `shine` would have around it
/// and what there is.
fn lets(shine: f64) -> f64 {
    shine / (2.0 * (2.0 - shine))
}

/// A wall of this temperature, K, that takes up the part `shine`.
pub(crate) fn beside(shine: f64, t: f64) -> Edge {
    Edge::Film(lets(shine), gives(t))
}

/// By how much more such a wall gives off when it is a K warmer, W/(m² K).
pub(crate) fn film(shine: f64, t: f64) -> f64 {
    lets(shine) * 4.0 * gives(t) / t
}

impl Light {
    /// `t`: how warm it is, K, to begin with.
    pub fn new(cells: &Cells, edges: &[Edge], t: f64) -> Light {
        Light {
            field: Carried::new(cells, edges, vec![gives(t); cells.count()]),
            entering: vec![0.0; edges.len()],
        }
    }

    /// One round for gas of these temperatures, K, `takes_up` 1/m; gives what light brings
    /// to each cell, W/m³, and by how much less for each K the cell is warmer.
    pub fn round(
        &mut self,
        cells: &Cells,
        edges: &[Edge],
        takes_up: &[f64],
        t: &[f64],
    ) -> Vec<[f64; 2]> {
        let ease = |k: f64| 1.0 / (3.0 * k.max(CLEAREST));
        let spread: Vec<f64> = (cells.inner())
            .map(|(_, a, b, s)| s.mean(ease(takes_up[a]), ease(takes_up[b])))
            .collect();
        let spread_out: Vec<f64> = (cells.bounds.iter())
            .map(|b| ease(takes_up[b.cell as usize]))
            .collect();
        let none = [vec![0.0; spread.len()], vec![0.0; spread_out.len()]];
        let taken: Vec<f64> = (takes_up.iter().zip(cells.volume))
            .map(|(k, v)| k * v)
            .collect();
        let made: Vec<f64> = taken.iter().zip(t).map(|(k, t)| k * gives(*t)).collect();
        let transport = Transport {
            flux: &none[0],
            seen: &[],
            flux_out: &none[1],
            spread: &spread,
            spread_out: &spread_out,
            edges,
            lit: &[],
            brings: &none[1],
            made: &made,
            taken: &taken,
            fixed: None,
            pace: Pace::AT_ONCE,
            first_order: true,
        };
        let goal = Goal {
            part: 1e-3,
            rounds: 20,
        };
        self.field.round(cells, &transport, Means::Grid(goal));
        let slope = self.field.gradient(cells);
        self.entering = (0..edges.len())
            .map(|i| self.field.enters(cells, &transport, &slope, i))
            .collect();
        (self.field.value.iter().zip(takes_up).zip(t))
            .map(|((g, k), t)| [k * (g - gives(*t)), 4.0 * k * gives(*t) / t])
            .collect()
    }
}
