// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part and a flow computed in turns until the wall between them has one
//! temperature and one flux of heat (docs/design/heat.md, "With a flow").
//!
//! The flow gets the temperature of the wall and gives films; the part gets
//! the films and gives the temperature. Done plainly this can creep, when the
//! film of the first cells is much stronger than that of the whole flow, or
//! swing. So each round uses what the last ones showed: it takes the mix of
//! them that would have changed least (Anderson 1965).

use super::compute::compute_heat_on;
use super::input::HeatStructure;
use super::result::HeatResult;
use super::wall::{film_by_place, wall_state};
use crate::{AnalysisError, Meshed, Watch};
use kangal_field::WallState;

/// How the rounds go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WithFlowOptions {
    /// They end when no place of the wall changes by more than this, K.
    pub settled: f64,
    pub rounds: usize,
    /// Earlier rounds that are looked at.
    pub remembered: usize,
}

impl Default for WithFlowOptions {
    fn default() -> Self {
        WithFlowOptions {
            settled: 0.01,
            rounds: 40,
            remembered: 6,
        }
    }
}

/// The two in agreement.
#[derive(Clone, Debug)]
pub struct WithFlow {
    pub heat: HeatResult,
    /// The last state of the walls as the flow gave it.
    pub flow: WallState,
    /// The largest change (K) of each round.
    pub changes: Vec<f64>,
    /// The heat (mW) the flow gave its walls less that which the part took
    /// from it, both in the last round.
    pub left: f64,
}

/// Settles condition `condition` of `structure`, whose faces are the walls of
/// the flow, whatever stands there as its action. `flow` computes the flow for
/// a temperature of the walls; `begin` is that of the first round, K.
pub fn settle_with_flow(
    structure: &HeatStructure,
    condition: usize,
    meshed: &[&Meshed],
    begin: f64,
    options: &WithFlowOptions,
    watch: &mut Watch,
    flow: &mut dyn FnMut(&WallState) -> Result<WallState, AnalysisError>,
) -> Result<WithFlow, AnalysisError> {
    let mut part = |s: &HeatStructure, w: &mut Watch| compute_heat_on(s, meshed, w);
    settle_part_with_flow(
        structure, condition, meshed, begin, options, watch, &mut part, flow,
    )
}

/// [`settle_with_flow`] of a part whose heat `part` computes, as when a
/// current in it makes some.
#[allow(clippy::too_many_arguments)]
pub fn settle_part_with_flow(
    structure: &HeatStructure,
    condition: usize,
    meshed: &[&Meshed],
    begin: f64,
    options: &WithFlowOptions,
    watch: &mut Watch,
    part: &mut dyn FnMut(&HeatStructure, &mut Watch) -> Result<HeatResult, AnalysisError>,
    flow: &mut dyn FnMut(&WallState) -> Result<WallState, AnalysisError>,
) -> Result<WithFlow, AnalysisError> {
    let mut structure = structure.clone();
    let Some(faces) = structure.conditions.get(condition).map(|c| c.faces.clone()) else {
        return Err(AnalysisError::BadInput("the condition of the flow"));
    };
    let nodes: usize = meshed.iter().map(|m| m.mesh.nodes.len()).sum();
    let none = vec![glam::DVec3::ZERO; nodes];
    let mut wall = wall_state(meshed, &vec![begin; nodes], &none, &faces)?;
    let mut mixer = Mixer::new(options.remembered);
    let mut changes: Vec<f64> = Vec::new();
    for _ in 0..options.rounds {
        if (watch.stopped)() {
            return Err(AnalysisError::Stopped);
        }
        let films = flow(&wall)?;
        structure.conditions[condition].action = film_by_place(&films, &faces)?;
        let heat = part(&structure, watch)?;
        let found = wall_state(meshed, &heat.temperature, &heat.flux, &faces)?;
        let pairs = found.temperature.iter().zip(&wall.temperature);
        let change = pairs
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, kangal_field::larger);
        if !change.is_finite() {
            return Err(AnalysisError::Solve(
                "flow and part give no number for the temperature of the wall".into(),
            ));
        }
        changes.push(change);
        if change <= options.settled {
            return Ok(WithFlow {
                left: films.heat() - heat.flows.conditions[condition],
                heat,
                flow: films,
                changes,
            });
        }
        wall.temperature = mixer.next(&wall.temperature, found.temperature);
        wall.flux = found.flux;
    }
    Err(AnalysisError::Solve(format!(
        "flow and part did not settle on one temperature of the wall; it still changed by {:.3} K",
        changes.last().copied().unwrap_or(f64::NAN)
    )))
}

/// Anderson's mixing of `x → g(x)`.
struct Mixer {
    most: usize,
    /// Differences of `g(x)` and of `g(x) - x` from round to round.
    steps: Vec<[Vec<f64>; 2]>,
    last: Option<[Vec<f64>; 2]>,
}

impl Mixer {
    fn new(most: usize) -> Mixer {
        Mixer {
            most,
            steps: Vec::new(),
            last: None,
        }
    }

    fn next(&mut self, x: &[f64], found: Vec<f64>) -> Vec<f64> {
        let minus =
            |a: &[f64], b: &[f64]| -> Vec<f64> { a.iter().zip(b).map(|(a, b)| a - b).collect() };
        let rest = minus(&found, x);
        if let Some([before, rest_before]) = self.last.take() {
            self.steps
                .push([minus(&found, &before), minus(&rest, &rest_before)]);
            if self.steps.len() > self.most {
                self.steps.remove(0);
            }
        }
        let mut out = found.clone();
        for (part, [step, _]) in self.parts(&rest).iter().zip(&self.steps) {
            out.iter_mut().zip(step).for_each(|(o, s)| *o -= part * s);
        }
        self.last = Some([found, rest]);
        out
    }

    /// The parts of the steps that leave the least of `rest`, by an
    /// orthogonal base; a step that adds nothing new gets none.
    fn parts(&self, rest: &[f64]) -> Vec<f64> {
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let n = self.steps.len();
        let mut base: Vec<Option<Vec<f64>>> = Vec::with_capacity(n);
        let mut upper = vec![vec![0.0; n]; n];
        // The newest first: the old ones matter least.
        for k in 0..n {
            let mut v = self.steps[n - 1 - k][1].clone();
            let size = dot(&v, &v).sqrt();
            for (j, b) in base.iter().enumerate() {
                let Some(b) = b else { continue };
                let part = dot(b, &v);
                upper[j][k] = part;
                v.iter_mut().zip(b).for_each(|(v, b)| *v -= part * b);
            }
            let left = dot(&v, &v).sqrt();
            if left <= 1e-8 * size || size == 0.0 {
                base.push(None);
                continue;
            }
            upper[k][k] = left;
            v.iter_mut().for_each(|v| *v /= left);
            base.push(Some(v));
        }
        let mut out = vec![0.0; n];
        for k in (0..n).rev() {
            let Some(b) = &base[k] else { continue };
            let known: f64 = (k + 1..n).map(|j| upper[k][j] * out[j]).sum();
            out[k] = (dot(b, rest) - known) / upper[k][k];
        }
        out.reverse();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A creeping round, `g(x) = x + 0.05 (b - A x)`, settles in about as
    /// many rounds as there are different directions.
    #[test]
    fn a_creeping_round_is_hurried() {
        let of = |x: &[f64]| -> Vec<f64> {
            let pull = [1.0, 2.0, 0.5, 4.0];
            (0..4)
                .map(|i| x[i] + 0.05 * (3.0 - pull[i] * x[i]))
                .collect()
        };
        let mut mixer = Mixer::new(6);
        let mut x = vec![0.0; 4];
        for _ in 0..7 {
            x = mixer.next(&x, of(&x));
        }
        for (x, pull) in x.iter().zip([1.0, 2.0, 0.5, 4.0]) {
            assert!((x - 3.0 / pull).abs() < 1e-6, "{x}");
        }
    }
}
