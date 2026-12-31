// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far natural motions are damped by the materials they strain
//! (docs/design/response-by-modes.md): each body counts with its share of the
//! strain energy (Raggett 1975; Johnson and Kienholz 1982). The full equations
//! take the same losses body by body (`full.rs`).

use super::super::Job;
use super::shaken::failed;
use crate::analysis::Study;
use crate::analysis_bodies::{is_structure, material_of_body, taking};
use crate::analysis_state::material;
use kangal_analysis::structure::{ModalBasis, Stiff};
use kangal_analysis::AnalysisError;
use kangal_matdata::Property;
use kangal_response::Damping;
use std::f64::consts::TAU;

/// The materials of the bodies of a study, and what they lose.
pub(super) struct Losses {
    /// In the order of the bodies.
    pub data: Vec<kangal_matdata::Material>,
    /// Of the critical damping, of materials without their own.
    otherwise: f64,
    /// Where they stand, K.
    kelvin: f64,
}

impl Losses {
    pub fn of(job: &Job, study: &Study, otherwise: f64) -> Result<Losses, AnalysisError> {
        let on: Vec<_> = match is_structure(job.a) {
            true => taking(job.a, job.source)
                .iter()
                .map(|t| material_of_body(job.a, study, job.source, t.entry))
                .collect(),
            false => vec![material(job.a, study, job.source)],
        };
        let on: Option<Vec<_>> = on.into_iter().collect();
        let on = on.ok_or(AnalysisError::BadInput("the material"))?;
        let data: Vec<_> = on.iter().map(|m| m.full_data()).collect();
        let loses =
            |m: &kangal_matdata::Material| m.has(Property::Damping) || m.has(Property::Relaxation);
        if !data.iter().any(loses) {
            return Err(AnalysisError::Condition(
                "no material here has a damping or a relaxation of its own: give one in the \
                 material window, or switch off \"Damping of the materials\""
                    .into(),
            ));
        }
        Ok(Losses {
            data,
            otherwise,
            kelvin: job.stands_at(),
        })
    }

    /// Does `m` lose by the shares of its stress that die away? A damping of
    /// its own counts before them.
    fn relaxes(m: &kangal_matdata::Material) -> bool {
        m.has(Property::Relaxation) && !m.has(Property::Damping)
    }

    /// The names of the materials that answer softer than at once.
    pub fn softer(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for m in self.data.iter().filter(|m| Losses::relaxes(m)) {
            if !out.contains(&m.name.as_str()) {
                out.push(&m.name);
            }
        }
        out
    }

    /// How stiff a material is while it swings with `frequency`, Hz, as times
    /// its stiffness: what gives the energy back, and what loses it.
    pub fn stiff(
        &self,
        m: &kangal_matdata::Material,
        frequency: f64,
    ) -> Result<Stiff, AnalysisError> {
        if !Losses::relaxes(m) {
            return Ok([1.0, 2.0 * self.ratio(m, frequency)?]);
        }
        let series = m.relaxation_at(self.kelvin);
        let series = series.map_err(|e| AnalysisError::Condition(format!("{}: {e}", m.name)))?;
        Ok(series.swinging(TAU * frequency))
    }

    /// The share of the critical damping of a material at `frequency`, Hz.
    pub fn ratio(
        &self,
        m: &kangal_matdata::Material,
        frequency: f64,
    ) -> Result<f64, AnalysisError> {
        if Losses::relaxes(m) {
            let [own, lost] = self.stiff(m, frequency)?;
            return Ok(0.5 * lost / own);
        }
        match m.has(Property::Damping) && frequency > 0.0 {
            true => (m.damping_ratio_at(self.kelvin, TAU * frequency))
                .map_err(|e| AnalysisError::Condition(format!("{}: {e}", m.name))),
            false => Ok(self.otherwise),
        }
    }
}

/// The damping of the motions of `basis`; `otherwise` is that of materials
/// without their own.
pub(super) fn by_material(
    job: &Job,
    study: &Study,
    basis: &ModalBasis,
    otherwise: f64,
    notes: &mut Vec<String>,
) -> Result<Damping, AnalysisError> {
    let losses = Losses::of(job, study, otherwise)?;
    let energies = basis.energies()?;
    let mut per_mode = Vec::with_capacity(energies.len());
    for (f, energy) in basis.frequencies.iter().zip(&energies) {
        let ratio = |m: &kangal_matdata::Material| losses.ratio(m, *f);
        let ratios: Vec<f64> = losses.data.iter().map(ratio).collect::<Result<_, _>>()?;
        let own = Damping::by_material(&ratios, std::slice::from_ref(energy)).map_err(failed)?;
        per_mode.extend(own.per_mode);
    }
    let least = per_mode.iter().copied().fold(f64::INFINITY, f64::min);
    let most = per_mode.iter().copied().fold(0.0, kangal_field::larger);
    notes.push(format!(
        "Damping of the materials: {:.2} to {:.2} % of the critical one, by the strain energy of \
         each natural motion in the bodies",
        100.0 * least,
        100.0 * most
    ));
    let softer = losses.softer();
    if !softer.is_empty() {
        notes.push(format!(
            "{} counts here as stiff as at once, with the loss of its relaxation; worked out by \
             the full equations it is as soft as it is at each frequency",
            softer.join(", ")
        ));
    }
    Ok(Damping {
        per_mode,
        ..Damping::default()
    })
}

/// Both together, motion by motion.
pub(super) fn added(a: &[f64], b: &[f64]) -> Vec<f64> {
    let more = b.iter().copied().chain(std::iter::repeat(0.0));
    a.iter().zip(more).map(|(a, b)| a + b).collect()
}
