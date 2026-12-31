// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the material stands: stress life or strain life.

use crate::curve::{Below, SnCurve};
use crate::error::{positive, FatigueError};
use crate::factors::Factors;
use crate::mean::{Limits, MeanStress};
use crate::strain::StrainLife;
use kangal_matdata::Material;

/// Life by the stress amplitude, for many cycles without yielding.
#[derive(Clone, Debug, PartialEq)]
pub struct StressLife {
    pub curve: SnCurve,
    pub mean: MeanStress,
    pub below: Below,
    pub factors: Factors,
    /// MPa; for Goodman, Gerber and the factor of the surface.
    pub tensile: Option<f64>,
    /// MPa; for Soderberg and to say where the part yields.
    pub yielding: Option<f64>,
    /// The damage sum at which the part fails; 1 after Miner.
    pub damage_limit: f64,
}

/// How life follows from the cycles at a node.
#[derive(Clone, Debug, PartialEq)]
pub enum Strength {
    Stress(StressLife),
    /// With local yielding: few cycles, notches.
    Strain(StrainLife),
}

impl StressLife {
    /// With Goodman's correction when the tensile strength is known, no
    /// factors and the damage sum of Miner.
    pub fn new(curve: SnCurve, tensile: Option<f64>, yielding: Option<f64>) -> StressLife {
        let mean = match tensile {
            Some(_) => MeanStress::Goodman,
            None => MeanStress::SmithWatsonTopper,
        };
        StressLife {
            // A curve for every ratio asks for no correction.
            mean: (curve.stress_ratio).map_or(MeanStress::None, |_| mean),
            curve,
            below: Below::default(),
            factors: Factors::default(),
            tensile,
            yielding,
            damage_limit: 1.0,
        }
    }

    /// The curve and the strengths of `material` at `t` kelvin. A strength
    /// that is not given stays unknown; a missing curve is an error
    /// ([`crate::estimate`] can make one). The mean stress is corrected by
    /// the material's own data where it has some ([`MeanStress::of`]).
    pub fn of(material: &Material, t: f64) -> Result<StressLife, FatigueError> {
        let own = Self::new(
            SnCurve::of(material, t)?,
            material.tensile_strength_at(t).ok(),
            material.yield_strength_at(t).ok(),
        );
        if !material.corrects_mean_stress() {
            return Ok(own);
        }
        let mean = match MeanStress::of(material, t)? {
            // Its data do not reach this temperature.
            MeanStress::Goodman => own.mean,
            measured => measured,
        };
        Ok(StressLife { mean, ..own })
    }

    pub(crate) fn limits(&self) -> Limits {
        Limits {
            tensile: self.tensile,
            yielding: self.yielding,
        }
    }

    pub(crate) fn check(&self) -> Result<(), FatigueError> {
        self.curve.check()?;
        self.mean.check(self.limits())?;
        positive(self.damage_limit, "the damage sum at failure")?;
        Ok(())
    }
}

impl Strength {
    pub(crate) fn damage_limit(&self) -> f64 {
        match self {
            Strength::Stress(s) => s.damage_limit,
            Strength::Strain(s) => s.damage_limit,
        }
    }

    pub(crate) fn estimated(&self) -> bool {
        match self {
            Strength::Stress(s) => s.curve.estimated,
            Strength::Strain(s) => s.estimated,
        }
    }
}
