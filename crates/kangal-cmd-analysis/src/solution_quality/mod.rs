// SPDX-License-Identifier: AGPL-3.0-or-later
//! Can a solution be relied on (docs/design/solution-quality.md)? Every body
//! is judged on its own mesh; `findings.rs` turns the numbers into what is
//! good and what is not with what to do about it, `places.rs` says where to
//! look, `peaks.rs` which of the highest stresses are false, `trial.rs` whether
//! one of them is real, `trend.rs` what the refinement did to the results.

pub(crate) mod findings;
mod heat_and_flow;
pub(crate) mod peaks;
pub(crate) mod places;
pub(crate) mod trend;
pub(crate) mod trial;

use crate::analysis::{Analysis, StressPeaks, Study};
use crate::analysis_source::Sources;
use crate::mesh_doubts::{self, Doubt};
use crate::picture::{Part, Solved};
use kangal_analysis::{mode_remainder, Judged, Meshed};
use std::sync::Arc;

/// A body and what was found of its solution.
pub(crate) struct BodyJudged {
    /// Its place among the bodies of the solution.
    pub(crate) part: usize,
    pub(crate) name: String,
    pub(crate) meshed: Arc<Meshed>,
    pub(crate) judged: Judged,
}

/// How good a mode is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ModeJudged {
    pub(crate) frequency: f64,
    /// The estimated error of its shape, percent.
    pub(crate) error: f64,
    /// What is left between the energies of its strain and its movement, as
    /// a part.
    pub(crate) remainder: Option<f64>,
}

impl ModeJudged {
    /// How much too high the frequency may be, as a part: a mesh is stiffer
    /// than the part, and the frequency errs by half the square of the shape.
    pub(crate) fn too_high(&self) -> f64 {
        (self.error / 100.0).powi(2) / 2.0
    }
}

/// A study judged.
pub(crate) struct Quality {
    /// Of a static case; for a frequency case the first mode. None for the
    /// other kinds: their stresses do not follow from the displacements alone.
    pub(crate) bodies: Vec<BodyJudged>,
    pub(crate) modes: Vec<ModeJudged>,
    /// The highest stresses, when the kind has any.
    pub(crate) peaks: Option<StressPeaks>,
    /// What the mesh cannot follow.
    pub(crate) doubts: Vec<Doubt>,
}

impl Quality {
    /// Judges `study`; the text key of the reason when it cannot be.
    pub(crate) fn of(
        a: &Analysis,
        study: &Study,
        sources: &Sources,
    ) -> Result<Quality, &'static str> {
        let solved = Solved::of(a, study, sources).ok_or("err_ana_no_result")?;
        let solution = study.solution.as_ref().ok_or("err_ana_no_result")?;
        let steps = 0..solved.fields.steps.len();
        let of_step = |step| {
            let parts = solved.parts.iter().enumerate();
            let own = parts.map(|(i, p)| body(&solved, i, p, step));
            own.collect::<Option<Vec<_>>>()
                .ok_or("err_ana_quality_no_mesh")
        };
        let is_linear = solution.as_static().is_some() || solution.as_frequency().is_some();
        if let Some(why) = solved.means_alone.filter(|_| is_linear) {
            return Err(why);
        }
        let bodies = if is_linear { of_step(0)? } else { Vec::new() };
        let mut modes = Vec::new();
        if let Some(values) = solution.as_frequency() {
            for (step, value) in steps.zip(&values.modes) {
                if crate::progress::cancelled() {
                    return Err("err_ana_stopped");
                }
                let own;
                let judged = match step {
                    0 => &bodies,
                    step => {
                        own = of_step(step)?;
                        &own
                    }
                };
                modes.push(mode(
                    a,
                    study,
                    sources,
                    &solved,
                    judged,
                    step,
                    value.frequency,
                ));
            }
        }
        Ok(Quality {
            peaks: peaks::of(a, study, sources.source.as_ref(), &solved.fields),
            bodies,
            modes,
            doubts: (sources.source.as_ref())
                .map_or_else(Vec::new, |s| mesh_doubts::of_mesh(a, study, s)),
        })
    }

    /// Does no body carry a stress?
    pub(crate) fn is_idle(&self) -> bool {
        !self.bodies.is_empty() && self.bodies.iter().all(|b| b.judged.idle)
    }

    /// The estimated error of the whole model, percent: the bodies count by
    /// their energy.
    pub(crate) fn error(&self) -> f64 {
        let energy: f64 = self.bodies.iter().map(|b| b.judged.energy).sum();
        let squares = self.bodies.iter();
        let squares = squares.map(|b| b.judged.error.powi(2) * b.judged.energy);
        match energy > 0.0 {
            true => (squares.sum::<f64>() / energy).sqrt(),
            false => 0.0,
        }
    }
}

/// Body `part` of the solution in `step`; `None` while its mesh is not at
/// hand.
fn body(solved: &Solved, i: usize, part: &Part, step: usize) -> Option<BodyJudged> {
    let inside = part.inside.as_ref()?;
    let step = solved.fields.steps.get(step)?;
    Some(BodyJudged {
        part: i,
        name: part.name.clone(),
        meshed: inside.meshed.clone(),
        judged: inside.judge(part, step)?,
    })
}

fn mode(
    a: &Analysis,
    study: &Study,
    sources: &Sources,
    solved: &Solved,
    bodies: &[BodyJudged],
    step: usize,
    frequency: f64,
) -> ModeJudged {
    let source = sources.source.as_ref();
    let shape = &solved.fields.steps[step].displacement;
    let moving = bodies.iter().map(|b| {
        let part = &solved.parts[b.part];
        let entry = part.body.and_then(|id| a.body(id));
        let density = source.and_then(|s| match entry {
            Some(e) => crate::analysis_bodies::material_of_body(a, study, s, e),
            None => crate::analysis_state::material(a, study, s),
        })?;
        let own = shape.get(part.nodes[0]..part.nodes[1])?;
        b.meshed.moving_mass(own, density.density).ok()
    });
    let moving: Option<f64> = moving.sum();
    let strain: f64 = bodies.iter().map(|b| b.judged.energy).sum();
    let squares = bodies.iter();
    let squares: f64 = squares
        .map(|b| b.judged.error.powi(2) * b.judged.energy)
        .sum();
    ModeJudged {
        frequency,
        error: if strain > 0.0 {
            (squares / strain).sqrt()
        } else {
            0.0
        },
        remainder: moving.and_then(|m| mode_remainder(strain, m, frequency)),
    }
}
