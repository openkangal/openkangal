// SPDX-License-Identifier: AGPL-3.0-or-later
//! A law whose material has directions of its own: the strain is turned into
//! them, stress and slope are turned back. Design:
//! `docs/design/nonlinear.md`, "A law of its own".

use super::super::logstrain::{congruent, lift};
use super::super::tensor::{product, transposed, UNIT};
use super::{About, OwnLaw, PointAnswer, PointFault, PointLaw, PointStep};

/// A law in the axes of its material.
#[derive(Clone, Debug)]
pub struct Turned {
    law: OwnLaw,
    /// The axes, as columns.
    axes: [[f64; 3]; 3],
}

/// How far axes may be from square and of length one.
const SQUARE: f64 = 1e-9;

impl Turned {
    /// `axes[k]` is axis `k` of the material seen from the body.
    pub fn new(law: OwnLaw, axes: [[f64; 3]; 3]) -> Turned {
        Turned {
            law,
            axes: transposed(&axes),
        }
    }
}

impl PointLaw for Turned {
    fn about(&self) -> About {
        self.law.about()
    }

    fn fault(&self) -> Option<&'static str> {
        let square = product(&transposed(&self.axes), &self.axes);
        let off = square.iter().zip(&UNIT);
        let mut off = off.flat_map(|(a, b)| a.iter().zip(b).map(|(a, b)| (a - b).abs()));
        // Written so that a value that is no number is refused.
        if !off.all(|v| v <= SQUARE) {
            return Some("the axes of its material are not square to each other");
        }
        self.law.unusable()
    }

    fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault> {
        // A stress goes back by `up`, so by the work of both a strain with
        // engineering shear comes by its transpose.
        let up = lift(&self.axes);
        let into = |v: &[f64; 6]| std::array::from_fn(|k| (0..6).map(|i| up[i][k] * v[i]).sum());
        let own = PointStep {
            strain: into(&step.strain),
            before: into(&step.before),
            ..*step
        };
        let mut out = self.law.answer(&own, kept, keeps)?;
        out.stress = up.map(|row| row.iter().zip(&out.stress).map(|(a, b)| a * b).sum());
        out.slope = out.slope.map(|slope| congruent(&up, &slope));
        Ok(out)
    }
}
