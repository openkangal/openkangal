// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finer meshes for the kinds that do not make them themselves
//! (docs/design/analysis-options.md, "Refinement"): the study is computed on
//! its mesh, its engine says how wrong each element is, and it is computed
//! again on a mesh made for that until the study is satisfied.

use super::{elastic, Computed, Job, OnMesh, Outcome};
use crate::analysis::{Refinement, RoundValue, Study, Values};
use crate::analysis_bodies::is_structure;
use crate::analysis_body_meshes::BodyMeshes;
use crate::build::Shape;
use glam::DVec3;
use kangal_analysis::finer::{compute_finer, Ending, ErrorEstimate, Finer, Round, ToMesh};
use kangal_analysis::structure::errors::shape_errors;
use kangal_analysis::{AnalysisError, MeshSpec, Meshed, Refine, Watch};
use std::sync::Arc;

/// Where a study is computed.
pub(crate) enum Place<'p, 'a> {
    /// On a single solid.
    Solid(&'p Shape),
    /// On several bodies.
    Bodies(&'p mut BodyMeshes<'a>),
}

/// A single solid with its mesh and the settings it was made with.
pub(crate) struct OnSolid<'s> {
    pub solid: &'s Shape,
    pub meshed: &'s Meshed,
    pub spec: MeshSpec,
}

/// What the engine layer is asked for.
pub(super) fn refine(r: Refinement) -> Refine {
    Refine {
        target: r.target,
        passes: r.passes as usize,
        settles: r.settles,
        by_stress: r.by_stress,
        most_nodes: r
            .most_nodes
            .map(|n| usize::try_from(n).unwrap_or(usize::MAX)),
        coarser: r.coarser,
    }
}

/// What `study` asks for, when it is not up to `engine`.
fn asked(engine: &dyn OnMesh, study: &Study) -> Option<Refinement> {
    study.refine.filter(|_| !engine.refines_itself())
}

/// The same of the study of `job`, or why it cannot be had here.
fn asked_of(engine: &dyn OnMesh, job: &Job) -> Result<Option<Refinement>, AnalysisError> {
    let refused = |why: &str| Err(AnalysisError::Condition(why.into()));
    let asked = asked(engine, job.study);
    if asked.is_some() && job.study.goes_by_steps() {
        // The error is told of loads that all grow alike.
        return refused(
            "its loads go by steps, and the mesh cannot be made finer by the error then: switch \
             the refinement off, or let the loads grow together",
        );
    }
    if asked.is_some() && job.a.ring_of(job.study.id).len() > 1 {
        // What comes back is compared node by node from round to round.
        return refused(
            "it is computed in rounds with another study, which need one mesh: switch the \
             refinement off",
        );
    }
    Ok(asked)
}

/// How long the progress of `study` is, in stages: each mesh after the first
/// one is a stage too.
pub(super) fn stages(engine: &dyn OnMesh, study: &Study) -> usize {
    let own = engine.stages(study);
    asked(engine, study).map_or(own, |r| r.passes as usize * (own + 1) - 1)
}

/// `job` on the mesh `on`, and on finer ones when its study asks for them;
/// `rounds` gets what each of these gave.
pub(crate) fn on_solid(
    engine: &dyn OnMesh,
    job: &mut Job,
    on: &OnSolid,
    watch: &mut Watch,
    rounds: &mut Vec<RoundValue>,
) -> Outcome {
    let solid = on.solid;
    let Some(asked) = asked_of(engine, job)? else {
        return engine.on_solid(job, solid, on.meshed, watch);
    };
    let stages = engine.stages(job.study) + 1;
    let body = [ToMesh {
        solid: &solid.solid,
        spec: &on.spec,
    }];
    let mut run = |meshes: &[&Meshed], watch: &mut Watch| {
        let out = engine.on_solid(job, solid, meshes[0], watch)?;
        let judged = engine.judge(job, Place::Solid(solid), meshes, &out, watch)?;
        job.telling.before += stages;
        Ok((out, judged))
    };
    let found = compute_finer(&body, &[on.meshed], refine(asked), watch, &mut run)?;
    Ok(finished(found, asked, rounds))
}

/// The same on several bodies, whose meshes come from `meshes`.
pub(crate) fn on_bodies(
    engine: &dyn OnMesh,
    job: &mut Job,
    meshes: &mut BodyMeshes,
    watch: &mut Watch,
    rounds: &mut Vec<RoundValue>,
) -> Outcome {
    let Some(asked) = asked_of(engine, job)? else {
        return engine.on_bodies(job, meshes, watch);
    };
    let study = job.study;
    let stages = engine.stages(study) + 1;
    let plan = meshes.plan(job.a, study)?.to_vec();
    let bodies: Vec<ToMesh> = (plan.iter())
        .map(|p| ToMesh {
            solid: p.solid,
            spec: &p.spec,
        })
        .collect();
    let first = meshes.make(job.a, study, None, watch)?;
    let first: Vec<&Meshed> = first.iter().map(|m| &**m).collect();
    let mut run = |on: &[&Meshed], watch: &mut Watch| {
        let own = on.iter().map(|m| Arc::new((*m).clone())).collect();
        meshes.put_instead(study.id, own);
        let out = engine.on_bodies(job, meshes, watch)?;
        let judged = engine.judge(job, Place::Bodies(meshes), on, &out, watch)?;
        job.telling.before += stages;
        Ok((out, judged))
    };
    let found = compute_finer(&bodies, &first, refine(asked), watch, &mut run);
    meshes.put_instead(study.id, Vec::new());
    Ok(finished(found?, asked, rounds))
}

impl Job<'_> {
    /// How wrong the shapes of `out`, each of its steps, are in the elements
    /// of `on`: ways to vibrate or to buckle.
    pub(super) fn shapes_off(
        &self,
        on: &[&Meshed],
        out: &Computed,
        watch: &Watch,
    ) -> Result<Option<Vec<ErrorEstimate>>, AnalysisError> {
        let materials: Vec<kangal_analysis::Material> = match is_structure(self.a) {
            true => self.materials().iter().map(|m| elastic(m)).collect(),
            false => vec![elastic(self.material()?.as_ref())],
        };
        let steps = out.fields.steps.iter();
        let shapes: Vec<&[DVec3]> = steps.map(|s| &s.displacement[..]).collect();
        Ok(shape_errors(&materials, on, &shapes, &watch.stopped))
    }
}

/// The result of the last mesh with what there is to say of all.
fn finished(found: Finer<Computed>, asked: Refinement, rounds: &mut Vec<RoundValue>) -> Computed {
    let mut out = found.result;
    out.meshes = found.meshes;
    let left = found.rounds.last().and_then(|r| r.error);
    let notes = &mut out.parts.notes;
    notes.extend(words_of(&found.ending, asked, left));
    notes.extend(left.and_then(|e| too_high(&out.values, e)));
    rounds.extend(found.rounds.iter().map(kept));
    out
}

pub(super) fn kept(r: &Round) -> RoundValue {
    RoundValue {
        nodes: r.nodes,
        elements: r.elements,
        error: r.error,
        value: r.value,
        change: r.change.filter(|c| c.is_finite()),
    }
}

/// What the error (percent) of its shapes makes of a frequency or a load
/// factor: a mesh is always too stiff.
fn too_high(values: &Values, error: f64) -> Option<String> {
    let (what, off) = match values {
        // Off by half the square of the part that is wrong.
        Values::Frequency(_) => ("the frequencies", error * error / 200.0),
        Values::Buckling(_) => ("the load factors", error * error / 100.0),
        _ => return None,
    };
    Some(format!(
        "With the error left in this mesh {what} are on average about {off:.2} % too high"
    ))
}

/// Why a refinement ended before what was `asked` for was reached; `left`:
/// the error of its last mesh. `None`: it was reached.
pub(super) fn words_of(ending: &Ending, asked: Refinement, left: Option<f64>) -> Option<String> {
    let error = left.map_or_else(
        || "an error that is not known".to_owned(),
        |e| format!("an error of {e:.1} %"),
    );
    let holds = format!("the results are those of the last mesh, with {error}");
    Some(match ending {
        Ending::Reached => return None,
        Ending::Rounds => {
            let missing = match left.is_some_and(|e| e <= asked.target) {
                true => "the value watched still changes",
                false => "the wanted error is not reached",
            };
            format!(
                "The mesh was made finer until {} meshes were used up, and {missing}: {holds}",
                asked.passes
            )
        }
        Ending::TooMany(nodes) => {
            format!("The next finer mesh would have {nodes} nodes, more than allowed: {holds}")
        }
        Ending::NotEstimated => {
            "The error could not be estimated, so the mesh was not made finer".to_owned()
        }
        Ending::Stuck => format!(
            "The last finer mesh was hardly better than the one before it, so no other was made: \
             {holds}"
        ),
        Ending::NoFiner => format!("The mesh settings allow no finer mesh: {holds}"),
        Ending::Failed(why) => failed(why, &holds),
    })
}

fn failed(why: &AnalysisError, holds: &str) -> String {
    format!("A finer mesh could not be computed ({why}): {holds}")
}

#[cfg(test)]
#[path = "finer_tests.rs"]
mod tests;
