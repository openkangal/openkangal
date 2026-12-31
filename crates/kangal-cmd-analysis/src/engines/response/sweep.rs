// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Harmonic Response study run through again for a study that goes on from how the
//! part swings at every frequency, as the sound it sends out does. Its fields
//! hold only the largest swing of each place; here are all frequencies, as
//! weights of the modes.

use super::super::loaded::single;
use super::super::Job;
use super::given::{excitations, range_of};
use super::shaken::{failed, G};
use super::{basis_of, Basis, Swung};
use crate::analysis::{Study, StudyKind, LOADED};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_structure::case_of;
use crate::build::Shape;
use kangal_analysis::structure::ModalBasis;
use kangal_analysis::{AnalysisError, Meshed, Watch};
use kangal_response::{
    harmonic, Complex, Damping, Excitation, Frame, FrequencyRange, Interpolation, Modes, Quantity,
    Verdict,
};
use std::sync::Arc;

pub(crate) struct Sweeping {
    pub(crate) basis: ModalBasis,
    /// What is to be said of the modes and of the dampers.
    pub(crate) notes: Vec<String>,
    /// Are there modes enough for the highest frequency?
    pub(crate) is_enough: bool,
    modes: Modes,
    damping: Damping,
    loads: Vec<Excitation>,
    range: FrequencyRange,
}

impl Sweeping {
    /// Lowest and highest, Hz.
    pub(crate) fn range(&self) -> [f64; 2] {
        [self.range.from, self.range.to]
    }

    /// The frequencies of the sweep, rising, all above zero, with more of
    /// them around the natural ones; `natural` instead of its own when
    /// something the part swings in has moved them.
    pub(crate) fn frequencies(&self, natural: Option<&[f64]>) -> Result<Vec<f64>, AnalysisError> {
        let moved = natural.map(|n| Modes::new(n, &self.damping)).transpose();
        let moved = moved.map_err(failed)?;
        let around = moved.as_ref().unwrap_or(&self.modes);
        let mut all = self.range.frequencies(around).map_err(failed)?;
        // Nothing sounds at rest.
        all.retain(|f| *f > 0.0);
        Ok(all)
    }

    /// For each frequency the weights of the patterns of the displacement
    /// ([`ModalBasis::displacement`]), seen from outside, mm.
    pub(crate) fn weights(
        &self,
        frequencies: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Vec<Complex>>, AnalysisError> {
        let run = harmonic(&self.modes, &self.loads, frequencies, stopped);
        let run = run.map_err(failed)?;
        let of = |i| run.weights(i, Quantity::Displacement, Frame::Absolute);
        Ok((0..frequencies.len()).map(of).collect())
    }

    /// How far a force of 1 N along each pattern moves the part along it at
    /// `frequency`; the patterns that are no modes do not follow.
    pub(crate) fn gives(&self, frequency: f64) -> Vec<Complex> {
        let omega = std::f64::consts::TAU * frequency;
        let modes = self.modes.len();
        let of = |k: usize| {
            let own = (k < modes).then(|| self.modes.transfer(k, omega));
            own.flatten().unwrap_or(Complex::ZERO)
        };
        (0..self.basis.displacement().len()).map(of).collect()
    }
}

/// The case that says what state the part of `study` is in. Its temperatures
/// would be two cases away from this one, so they are refused.
fn state<'a>(job: &Job<'a>, study: &Study) -> Result<Option<&'a Study>, AnalysisError> {
    let found = study.input(LOADED).and_then(|i| job.a.study(i.from));
    match found {
        Some(s) if s.is_warmed() => Err(AnalysisError::Condition(format!(
            "{} takes temperatures: they cannot be followed into this study yet",
            s.name
        ))),
        found => Ok(found),
    }
}

/// The Harmonic Response study `study` on the mesh of its single solid.
pub(crate) fn sweep_on_solid(
    job: &Job,
    study: &Study,
    solid: &Shape,
    meshed: &Meshed,
    watch: &mut Watch,
) -> Result<Sweeping, AnalysisError> {
    let (structure, loads) = single(job, study, solid)?;
    let stands = state(job, study)?
        .map(|s| single(job, s, solid))
        .transpose()?;
    let stands = stands.as_ref().map(|(s, l)| (s, l.as_slice()));
    let on = [meshed];
    let own = Swung::of(study, (&structure, &[]), loads, stands, &on, watch)?;
    let basis = basis_of(job, &own, watch)?;
    swept(study, basis)
}

/// The same on several bodies, with their meshes.
pub(crate) fn sweep_on_bodies(
    job: &Job,
    study: &Study,
    meshes: &mut BodyMeshes,
    watch: &mut Watch,
) -> Result<(Sweeping, Vec<Arc<Meshed>>), AnalysisError> {
    let plan = meshes.plan(job.a, study)?;
    let own = case_of(job.a, study, job.source, plan)?;
    let stands = state(job, study)?.map(|s| case_of(job.a, s, job.source, plan));
    let stands = stands.transpose()?;
    let made = meshes.make(job.a, study, None, watch)?;
    let on: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
    let stands = stands.as_ref().map(|s| (&s.structure, s.loads.as_slice()));
    let shaken = (&own.structure, own.dampers.as_slice());
    let swung = Swung::of(study, shaken, own.loads, stands, &on, watch)?;
    let basis = basis_of(job, &swung, watch)?;
    Ok((swept(study, basis)?, made))
}

fn swept(study: &Study, own: Basis) -> Result<Sweeping, AnalysisError> {
    const NONE: AnalysisError = AnalysisError::BadInput("the shaking");
    let StudyKind::Harmonic(sweep) = study.kind else {
        return Err(NONE);
    };
    let basis = own.modes;
    let shaking = study.kind.shaking().ok_or(NONE)?;
    let modes = basis.modes(&own.damping)?;
    // A base is given in g, loads as times their size.
    let unit = if shaking.by.axis().is_some() { G } else { 1.0 };
    let loads = excitations(study, &basis, unit, Interpolation::Linear)?;
    let range = range_of(sweep);
    let mut notes = own.notes;
    if sweep.full {
        notes.push(format!(
            "{} is worked out by the full equations, but here its natural motions are taken, each \
             with its own damping",
            study.name
        ));
    }
    let enough = basis.coverage(0, &modes, sweep.to).verdict(true) == Verdict::Enough;
    Ok(Sweeping {
        is_enough: enough,
        notes,
        damping: own.damping,
        modes,
        loads,
        range,
        basis,
    })
}
