// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a structure swings, from its full equations: every damper as it is and
//! every body with the loss of its material, whatever they do to the natural
//! motions (docs/design/response-by-modes.md, "By the full equations").

use super::damper::damper_pulls;
use super::linear::{loaded_error, options, Linear};
use super::modes::prestress;
use super::response::{as_it_stands, densities, Given};
use super::{Damper, Load, Shake, Structure, StructureResult};
use crate::{AnalysisError, Meshed, Watch};
pub use kangal_fe::loaded::Stiff;
use kangal_fe::loaded::{FullEquations, FullRequest};
use kangal_response::{Complex, Frame, Quantity};
use std::f64::consts::TAU;

const BUCKLES: &str = "it buckles under the loads it stands under";

/// What swings, and how it is shaken.
pub struct FullCase<'a> {
    pub structure: &'a Structure<'a>,
    pub meshed: &'a [&'a Meshed],
    /// Loads, or all restraints together.
    pub shake: &'a Shake,
    /// The loads and the static result it stands under all the time.
    pub state: Option<(&'a [Load], &'a StructureResult)>,
    pub dampers: &'a [Damper],
    /// The group of every body, from 0 on: bodies of one loss are one group.
    pub groups: &'a [usize],
}

/// The equations with their force.
pub struct FullWay {
    equations: FullEquations,
    force: Vec<f64>,
    /// The base moves everywhere like this, three numbers per node.
    base: Option<Vec<f64>>,
}

/// A motion with its damping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FullMotion {
    /// Hz; 0 for one that only creeps back.
    pub frequency: f64,
    /// How fast it dies out, 1/s: `exp(-rate t)` of it is left.
    pub rate: f64,
}

impl FullMotion {
    /// The share of the critical damping.
    pub fn ratio(&self) -> f64 {
        self.rate / self.rate.hypot(TAU * self.frequency)
    }
}

/// The swing at many frequencies: patterns, and how much of each.
pub struct FullSwing {
    /// Three numbers per node each; the last one is the motion of the base,
    /// when there is one.
    pub displacement: Vec<Vec<f64>>,
    /// Full solutions that were made.
    pub solutions: usize,
    /// The most that was left of the force where it was looked at.
    pub remainder: f64,
    /// rad/s.
    omega: Vec<f64>,
    weights: Vec<Vec<Complex>>,
    base: bool,
}

impl FullWay {
    pub fn new(case: &FullCase, watch: &mut Watch) -> Result<FullWay, AnalysisError> {
        if matches!(case.shake, Shake::Supports { .. }) {
            return Err(AnalysisError::Condition(
                "one support that moves alone is worked out by natural motions only: choose them \
                 under Worked out by, or let all supports move"
                    .into(),
            ));
        }
        let state = case.state.map(|s| s.1);
        // What is said of the joints is said with the natural motions.
        let held = as_it_stands(case.structure, state, &mut Vec::new());
        let densities = densities(case.structure)?;
        let given = Given::of(&held, case.meshed, case.shake, watch)?;
        let stress = (case.state).map(|s| prestress(case.structure, s));
        let stress = stress.transpose()?;
        let dampers = damper_pulls(case.structure, case.meshed, case.dampers)?;
        let model = Linear::whole(&held, case.meshed)?;
        let request = FullRequest {
            densities: &densities,
            stress: stress.as_deref(),
            groups: case.groups,
            dampers: &dampers,
        };
        let how = options(&watch.stopped);
        let equations =
            FullEquations::new(&model, &request, &how).map_err(|e| loaded_error(e, BUCKLES))?;
        let nodes: usize = case.meshed.iter().map(|m| m.mesh.nodes.len()).sum();
        let (force, base) = match &given {
            Given::Forces(f) => {
                let own = equations.forces(f).map_err(|e| loaded_error(e, BUCKLES))?;
                (own, None)
            }
            Given::Base(a) => (equations.inertia(*a), Some(a.repeat(nodes))),
            Given::Carried(_) => return Err(AnalysisError::BadInput("the shaking")),
        };
        Ok(FullWay {
            equations,
            force,
            base,
        })
    }

    /// The motions up to `highest` Hz, at most about `most`, the slowest swing
    /// first and what does not swing last. `stiff`: how each group of bodies
    /// answers while it swings, and the joints last. `false`: there may be
    /// more.
    pub fn motions(
        &self,
        stiff: &[Stiff],
        highest: f64,
        most: usize,
        watch: &Watch,
    ) -> Result<(Vec<FullMotion>, bool), AnalysisError> {
        let range = [0.0, TAU * highest];
        let stopped = || (watch.stopped)();
        let found = self.equations.motions(stiff, range, most, &stopped);
        let (all, complete) = found.map_err(|e| loaded_error(e, BUCKLES))?;
        let of = |m: &kangal_linsolve::quadratic::DampedMotion| FullMotion {
            frequency: match m.swings() {
                true => m.l.im / TAU,
                false => 0.0,
            },
            rate: -m.l.re,
        };
        Ok((all.iter().map(of).collect(), complete))
    }

    /// The answer at `frequencies`, Hz, rising; `stiff` as in
    /// [`FullWay::motions`], for each of them.
    pub fn swing(
        &self,
        frequencies: &[f64],
        stiff: Vec<Vec<Stiff>>,
        watch: &Watch,
    ) -> Result<FullSwing, AnalysisError> {
        if stiff.len() != frequencies.len() {
            return Err(AnalysisError::BadInput("the damping at each frequency"));
        }
        let omega: Vec<f64> = frequencies.iter().map(|f| TAU * f).collect();
        let places: Vec<_> = omega.iter().copied().zip(stiff).collect();
        let stopped = || (watch.stopped)();
        let found = self.equations.answer(&self.force, &places, &stopped);
        let found = found.map_err(|e| loaded_error(e, BUCKLES))?;
        let mut displacement = found.patterns;
        displacement.extend(self.base.clone());
        let own = |w: Vec<_>| -> Vec<Complex> {
            w.iter()
                .map(|w: &kangal_linsolve::c64| Complex::new(w.re, w.im))
                .collect()
        };
        Ok(FullSwing {
            displacement,
            solutions: found.solutions,
            remainder: found.remainder,
            omega,
            weights: found.weights.into_iter().map(own).collect(),
            base: self.base.is_some(),
        })
    }
}

impl FullSwing {
    /// Is the last pattern the motion of the base, which strains nothing?
    pub fn has_base(&self) -> bool {
        self.base
    }

    /// The weights of the patterns at frequency number `i` for a shaking
    /// `size` times as strong; a base is given by its acceleration. Seen from
    /// outside the place of a base that is shaken with 0 Hz is no number.
    pub fn weights(&self, i: usize, size: f64, quantity: Quantity, frame: Frame) -> Vec<Complex> {
        let omega = self.omega[i];
        let turned = Complex::I * omega;
        let factor = match quantity {
            Quantity::Displacement => Complex::ONE,
            Quantity::Velocity => turned,
            Quantity::Acceleration => turned * turned,
        };
        let inner = self.weights[i].iter().map(|w| *w * factor * size);
        let base = self.base.then(|| match (frame, quantity) {
            (Frame::Relative, _) => Complex::ZERO,
            (_, Quantity::Acceleration) => Complex::from(size),
            _ => factor * (-size / (omega * omega)),
        });
        inner.chain(base).collect()
    }
}
