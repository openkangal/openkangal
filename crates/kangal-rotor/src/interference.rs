// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bladed wheels: which modes the vanes beside them and the engine orders
//! drive, and at which speeds.
//!
//! A load that is at rest and comes `order` times a turn drives a mode only
//! when both fit: its **frequency** (`order` times the speed) and its
//! **shape**: the nodal diameters the order makes in the wheel. On the
//! diagram of frequency over nodal diameters (named after Singh, Vargo,
//! Schiffer and Dello, ASME 1988) that is where a mode meets the line of the
//! speed.

use std::f64::consts::TAU;

/// The nodal diameters that `order` loads around the wheel make in one of
/// `blades` equal sectors, `min(order mod blades, blades - order mod blades)`.
pub fn driven_diameter(order: usize, blades: usize) -> usize {
    let left = order % blades;
    left.min(blades - left)
}

/// A mode of the wheel over the speed: `f² = f0² + b speed²` (Hz, turns per
/// second), Campbell's rule for blades that the pull of the turning stiffens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiameterLine {
    pub diameters: usize,
    /// Its number among those with these nodal diameters, from 1.
    pub number: usize,
    /// At rest, Hz, squared.
    square: f64,
    /// The rise with the square of the speed.
    rise: f64,
}

impl DiameterLine {
    /// Through the frequency (Hz) at two speeds (rad/s).
    pub fn through(
        diameters: usize,
        number: usize,
        [(s1, f1), (s2, f2)]: [(f64, f64); 2],
    ) -> DiameterLine {
        let [a, b] = [s1, s2].map(|s| (s / TAU).powi(2));
        let rise = if a == b {
            0.0
        } else {
            (f2 * f2 - f1 * f1) / (b - a)
        };
        DiameterLine {
            diameters,
            number,
            square: f1 * f1 - rise * a,
            rise,
        }
    }

    /// Hz at `speed`, rad/s; zero where it has no balance any more.
    pub fn at(&self, speed: f64) -> f64 {
        let turns = speed / TAU;
        (self.square + self.rise * turns * turns).max(0.0).sqrt()
    }

    /// The speed (rad/s) at which `order` meets it; `None` when it always
    /// stays above.
    pub fn met_by(&self, order: usize) -> Option<f64> {
        let left = (order * order) as f64 - self.rise;
        (left > 0.0).then(|| TAU * (self.square / left).sqrt())
    }
}

/// An order that drives a mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interference {
    /// The number of the mode in the list given.
    pub line: usize,
    pub order: usize,
    /// rad/s.
    pub speed: f64,
    /// How far that is from the running speed, as a part of it; below zero:
    /// passed on the way up.
    pub margin: f64,
}

/// Where the orders meet modes whose nodal diameters they drive, at speeds up
/// to `1 + beyond` times the `running` one (rad/s), the closest to it first.
///
/// `sources`: loads around the wheel, such as the vanes of the stator, or 1
/// for the engine orders; of each its first `harmonics` multiples count.
pub fn interferences(
    lines: &[DiameterLine],
    blades: usize,
    sources: &[usize],
    harmonics: usize,
    running: f64,
    beyond: f64,
) -> Vec<Interference> {
    let mut orders: Vec<usize> = (sources.iter())
        .flat_map(|s| (1..=harmonics).map(move |k| s * k))
        .filter(|o| *o > 0)
        .collect();
    orders.sort_unstable();
    orders.dedup();
    let mut out = Vec::new();
    for order in orders {
        let driven = driven_diameter(order, blades);
        for (line, mode) in lines.iter().enumerate().filter(|l| l.1.diameters == driven) {
            let Some(speed) = mode.met_by(order) else {
                continue;
            };
            let margin = (speed - running) / running;
            if margin <= beyond {
                out.push(Interference {
                    line,
                    order,
                    speed,
                    margin,
                });
            }
        }
    }
    out.sort_by(|a, b| a.margin.abs().total_cmp(&b.margin.abs()));
    out
}
