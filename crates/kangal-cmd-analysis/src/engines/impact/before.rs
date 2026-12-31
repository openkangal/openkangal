// SPDX-License-Identifier: AGPL-3.0-or-later
//! The state a blow starts from (docs/design/impact-cases.md, "Starting
//! from a loaded state"): that of a static case with its own supports and
//! loads, worked out again on the same meshes. What acts afterwards is what
//! stands in the blow itself.

use crate::analysis::LOADED;
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_structure::case_of;
use crate::build::Shape;
use crate::engines::loaded::{single, UNLINKED};
use crate::engines::Job;
use kangal_analysis::structure::impact::Before;
use kangal_analysis::structure::{compute_structure_on, Load, Structure};
use kangal_analysis::{AnalysisError, Meshed, Watch};

fn solved(
    job: &Job,
    stands: &Structure,
    loads: &[Load],
    on: &[&Meshed],
    watch: &mut Watch,
) -> Result<Before, AnalysisError> {
    let warm = |l: &Load| matches!(l, Load::Heat { .. } | Load::Warmed { .. });
    // The blow would take what the warmth lengthens for a strain.
    if job.temperatures().is_some() || loads.iter().any(warm) {
        return Err(AnalysisError::Condition(
            "the case it starts from is warmed, and warming does not act in an impact: start \
             from one without temperatures"
                .into(),
        ));
    }
    let state = compute_structure_on(stands, on, loads, watch)?;
    Ok(Before::of(&state))
}

/// Of a single solid; `None` when it starts free of stress.
pub(super) fn of_solid(
    job: &Job,
    solid: &Shape,
    meshed: &Meshed,
    watch: &mut Watch,
) -> Result<Option<Before>, AnalysisError> {
    if job.study.input(LOADED).is_none() {
        return Ok(None);
    }
    let from = job.loaded().ok_or(UNLINKED)?;
    let (stands, loads) = single(job, from, solid)?;
    solved(job, &stands, &loads, &[meshed], watch).map(Some)
}

/// Of several bodies, on their meshes `on`.
pub(super) fn of_bodies(
    job: &Job,
    meshes: &mut BodyMeshes,
    on: &[&Meshed],
    watch: &mut Watch,
) -> Result<Option<Before>, AnalysisError> {
    if job.study.input(LOADED).is_none() {
        return Ok(None);
    }
    let from = job.loaded().ok_or(UNLINKED)?;
    let state = case_of(job.a, from, job.source, meshes.plan(job.a, job.study)?)?;
    solved(job, &state.structure, &state.loads, on, watch).map(Some)
}
