// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who Warms Whom study (docs/design/cooling-items.md): what each heat of a
//! Steady Heat study does to the warm places, and each body against its limit.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::list::Entry;
use crate::analysis::{SolvedBody, Study, Values, TOLD_HEATS};
use crate::analysis_bodies::taking;
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::engines::heat_whom::{of_bodies, of_solid, Whom};
use crate::engines::{Computed, Job, OnMesh, Outcome, Parts};
use kangal_analysis::{AnalysisError, Meshed, Watch};

struct WhomEngine;

/// The bodies there are, for the list in the dialog.
fn entries(source: &Source) -> Vec<Entry> {
    let own = source.solids().map(|s| Entry {
        id: s.feature.0.to_string(),
        name: source.name(s.feature),
        asks: vec!["limited", "limit", "inside"],
    });
    own.collect()
}

/// The study whose heats are told apart.
fn heat_of<'a>(job: &Job<'a>) -> Result<&'a Study, AnalysisError> {
    let fed = job.fed.iter().find(|f| f.input.what == TOLD_HEATS);
    let study = fed.and_then(|f| job.a.study(f.input.from));
    study.ok_or(AnalysisError::BadInput("the study of heat"))
}

/// `ids`: the names of the bodies in the list of the study.
fn told(job: &Job, whom: Whom, ids: &[String], bodies: Vec<SolvedBody>) -> Computed {
    Computed {
        values: Values::Form(outcome::values(job.study, &whom, ids)),
        elements: whom.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies,
            ..Parts::default()
        },
        fields: whom.fields,
    }
}

impl OnMesh for WhomEngine {
    /// The state, that without heat, and as many as there are heats, which the
    /// study does not know yet.
    fn stages(&self, _study: &Study) -> usize {
        8
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let whom = of_solid(job, heat_of(job)?, solid, meshed, watch)?;
        Ok(told(job, whom, &[solid.feature.0.to_string()], Vec::new()))
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let whom = of_bodies(job, heat_of(job)?, meshes, watch)?;
        let on = taking(job.a, job.source);
        let ids: Vec<String> = on.iter().map(|t| t.solid.feature.0.to_string()).collect();
        let fed = job.fed.iter().find(|f| f.input.what == TOLD_HEATS);
        let bodies = fed.map_or_else(Vec::new, |f| f.solution.bodies.clone());
        Ok(told(job, whom, &ids, bodies))
    }
}
