// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a computed flow can be trusted: what is balanced, how well the
//! walls are resolved, and a plain verdict with its reasons.

use crate::{Flow, Round, Turbulence, WallValue};
use glam::DVec3;

/// How good it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    Good,
    /// Fit for comparing designs, not for a last value.
    Usable,
    Doubtful,
}

/// One reason for less than a good verdict.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Finding {
    /// The rounds ended before the flow stood still: the last residual.
    NotFinished(f64),
    /// Volume lost or won, over what enters.
    MassLost(f64),
    /// Heat lost or won, over what passes.
    HeatLost(f64),
    /// The first cell reaches too far into the layer at the wall: its speed
    /// over the mean speed of the flow.
    CoarseWalls(f64),
    /// The first cell lies where neither the thin film nor the logarithmic law
    /// holds well: share of the wall.
    BetweenLaws(f64),
    /// The first cell lies beyond the layer: its mean distance in wall units.
    BeyondLayer(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Quality {
    pub verdict: Verdict,
    pub findings: Vec<Finding>,
    /// The last residuals.
    pub mass: f64,
    pub momentum: f64,
    pub energy: f64,
    pub mass_error: f64,
    /// Heat not balanced over the heat that passes; zero without heat.
    pub heat_error: f64,
    /// Smallest, mean over the area and largest distance of the first cells
    /// from the walls, in wall units.
    pub y_plus: [f64; 3],
    /// Mean speed in the cells at the walls over that of the whole flow.
    pub wall_speed: f64,
}

/// What a flow is judged by, of a liquid or a gas.
pub(crate) struct Judged<'a> {
    pub velocity: &'a [DVec3],
    pub walls: &'a [WallValue],
    pub rounds: &'a [Round],
    pub converged: bool,
    pub mass_error: f64,
    /// Heat or energy not balanced, over what passes.
    pub heat_error: f64,
}

impl Flow {
    /// `volume`: that of the cells (`Mesh::volume`).
    pub fn quality(&self, volume: &[f64], turbulence: Turbulence) -> Quality {
        let judged = Judged {
            velocity: &self.velocity,
            walls: &self.walls,
            rounds: &self.rounds,
            converged: self.converged,
            mass_error: self.mass_error,
            heat_error: if self.heat_error == 0.0 {
                0.0
            } else {
                self.heat_error / self.heat_passing().max(f64::MIN_POSITIVE)
            },
        };
        judged.quality(volume, turbulence)
    }

    /// Heat that passes through walls or is carried from opening to opening.
    fn heat_passing(&self) -> f64 {
        let walls: f64 = (self.walls.iter())
            .map(|w| (w.heat * w.area.length()).abs())
            .sum();
        let carried: f64 = self.openings.iter().map(|o| o.heat).sum::<f64>().abs();
        // Heat that burning turns over leaves as much as enters.
        let fed = self.burnt.as_ref().map_or(0.0, |b| b.fed);
        (0.5 * walls).max(carried).max(fed)
    }
}

impl Judged<'_> {
    pub fn quality(&self, volume: &[f64], turbulence: Turbulence) -> Quality {
        let last = self.rounds.last().cloned().unwrap_or_default();
        let (y_plus, wall_speed) = self.at_walls(volume);
        let mut out = Quality {
            verdict: Verdict::Good,
            findings: Vec::new(),
            mass: last.mass,
            momentum: last.momentum,
            energy: last.energy,
            mass_error: self.mass_error.abs(),
            heat_error: self.heat_error.abs(),
            y_plus,
            wall_speed,
        };
        if !self.converged {
            let off = last.worst();
            out.note(Finding::NotFinished(off), off, 1e-4, 1e-3);
        }
        let mass = out.mass_error;
        out.note(Finding::MassLost(mass), mass, 1e-4, 1e-2);
        let heat = out.heat_error;
        out.note(Finding::HeatLost(heat), heat, 1e-3, 2e-2);
        if turbulence == Turbulence::Laminar {
            out.note(Finding::CoarseWalls(wall_speed), wall_speed, 0.35, 0.6);
        } else {
            let between = self.share_between_laws();
            out.note(Finding::BetweenLaws(between), between, 0.5, 2.0);
            out.note(Finding::BeyondLayer(y_plus[1]), y_plus[1], 300.0, 1000.0);
        }
        out
    }

    fn at_walls(&self, volume: &[f64]) -> ([f64; 3], f64) {
        let (mut y, mut area, mut speed) = ([f64::MAX, 0.0, 0.0], 0.0, 0.0);
        for w in self.walls.iter().filter(|w| w.shear.length_squared() > 0.0) {
            let size = w.area.length();
            y[0] = y[0].min(w.y_plus);
            y[1] += w.y_plus * size;
            y[2] = y[2].max(w.y_plus);
            area += size;
            speed += self.velocity[w.cell as usize].length() * size;
        }
        if area == 0.0 {
            return ([0.0; 3], 0.0);
        }
        y[1] /= area;
        let (mut mean, mut all) = (0.0, 0.0);
        for (u, v) in self.velocity.iter().zip(volume) {
            mean += u.length() * v;
            all += v;
        }
        (y, speed / area / (mean / all).max(f64::MIN_POSITIVE))
    }

    /// Between 5 and 25 wall units the law at the wall is a mixture.
    fn share_between_laws(&self) -> f64 {
        let sum = |all: bool| -> f64 {
            (self.walls.iter())
                .filter(|w| all || (5.0..25.0).contains(&w.y_plus))
                .map(|w| w.area.length())
                .sum()
        };
        sum(false) / sum(true).max(f64::MIN_POSITIVE)
    }
}

impl Quality {
    /// Keeps a finding when `value` is above what is good, and lowers the
    /// verdict: once, or twice above what is usable.
    fn note(&mut self, finding: Finding, value: f64, good: f64, usable: f64) {
        if value <= good {
            return;
        }
        let verdict = if value <= usable {
            Verdict::Usable
        } else {
            Verdict::Doubtful
        };
        self.verdict = self.verdict.max(verdict);
        self.findings.push(finding);
    }
}

/// What a value tends to when the cells get finer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extrapolated {
    pub value: f64,
    /// How far the finest value is from it, with a margin of safety of 1.25
    /// for three sizes and 3 for two (Roache's grid convergence index).
    pub error: f64,
    /// Observed order; 2 is assumed when only two values are given.
    pub order: f64,
}

/// Orders between which three sizes are believed as they are.
const LOWEST: f64 = 0.95;
const HIGHEST: f64 = 3.05;

/// From the same value on two or three sizes of cells, finest first, each
/// `ratio` times as large as the one before. `None` when the values go to and
/// fro, so that no limit can be told.
pub fn extrapolate(values: &[f64], ratio: f64) -> Option<Extrapolated> {
    let (fine, middle) = (*values.first()?, *values.get(1)?);
    let step = middle - fine;
    let (order, margin) = match values.get(2) {
        None => (2.0, 3.0),
        Some(coarse) => {
            let before = coarse - middle;
            if step == 0.0 {
                (2.0, 1.25)
            } else if before / step <= 1.0 {
                return None;
            } else {
                ((before / step).ln() / ratio.ln(), 1.25)
            }
        }
    };
    let differ = (values.windows(2).map(|v| (v[1] - v[0]).abs())).fold(0.0, kangal_field::larger);
    // An order far from those of the scheme is chance: neither a limit far off nor a small
    // doubt may rest on it.
    let rest = step / (ratio.powf(order.min(HIGHEST)) - 1.0);
    let error = margin * rest.abs();
    let three = values.len() > 2;
    let (rest, error) = if three && order < LOWEST {
        (rest.clamp(-differ, differ), error.min(margin * differ))
    } else if three && order > HIGHEST {
        (rest, error.max(margin * differ))
    } else {
        (rest, error)
    };
    Some(Extrapolated {
        value: fine - rest,
        error,
        order,
    })
}
