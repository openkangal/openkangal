// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies as warm as another study has them, each with its mean temperature
//! (docs/design/study-loops.md, "Warm conductors"): for engines whose bodies
//! have one value of a material each.

use super::temperatures::chosen;
use super::{BodyOf, Job};
use crate::analysis_sensors::ZERO_CELSIUS;
use kangal_analysis::AnalysisError;

/// A body whose ends of warmth are further apart than this, K, is told.
const TOLD: f64 = 20.0;

impl Job<'_> {
    /// K of each of `bodies`, all as the materials are taken when no study of
    /// heat goes in, and what to say of it.
    pub(crate) fn kelvin_of(
        &self,
        bodies: &[BodyOf],
    ) -> Result<(Vec<f64>, Vec<String>), AnalysisError> {
        let Some(fed) = self.temperatures() else {
            return Ok((vec![self.kelvin(); bodies.len()], Vec::new()));
        };
        const OTHER: AnalysisError = AnalysisError::BadInput("the temperatures of the bodies");
        let all = chosen(fed)?;
        let meshes = self.meshes_from.iter().filter(|m| m.0 == fed.input.from);
        let meshes: Vec<_> = meshes.map(|m| &m.1).collect();
        let nodes: usize = meshes.iter().map(|m| m.nodes()).sum();
        if meshes.len() != bodies.len() || nodes != all.len() {
            return Err(OTHER);
        }
        let mut rest = &all[..];
        let (mut out, mut notes) = (Vec::new(), Vec::new());
        for (b, mesh) in bodies.iter().zip(meshes) {
            let (own, others) = rest.split_at(mesh.nodes());
            rest = others;
            let mean = mesh.mean(own).filter(|v| v.is_finite()).ok_or(OTHER)?;
            let low = own.iter().copied().fold(f64::INFINITY, f64::min);
            let high = own.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let celsius = |k: f64| k - ZERO_CELSIUS;
            if high - low > TOLD {
                notes.push(format!(
                    "The material of {} is taken at its mean temperature, {:.1} \u{b0}C; its places \
                     are between {:.1} and {:.1} \u{b0}C",
                    b.name,
                    celsius(mean),
                    celsius(low),
                    celsius(high)
                ));
            }
            out.push(mean);
        }
        Ok((out, notes))
    }
}
