// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a temperature of a steady study of heat changes with the shape
//! (docs/design/adjoint.md, "Heat").

use super::adjoint::{one_solid, Sought};
use super::heat::structure_alone;
use super::{BodyOf, Job};
use crate::analysis_bodies::mesh_with_groups;
use crate::analysis_case::mesh_spec;
use kangal_analysis::adjoint::{follow_heat, Warmth};
use kangal_analysis::{AnalysisError, Watch};
use kangal_field::Sensitivity;

pub(super) fn sensitivity(
    job: &Job,
    bodies: &[BodyOf],
    sought: Sought,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    let solid = one_solid(job, bodies)?;
    let what = match sought {
        Sought::Temperature(at) => Warmth::At(at),
        Sought::MeanTemperature => Warmth::Mean,
        _ => Warmth::Highest,
    };
    let spec = mesh_spec(
        &mesh_with_groups(job.a, job.a.mesh_of(job.study)),
        solid,
        job.source,
    );
    let meshed = kangal_analysis::mesh(&solid.solid, &spec, watch)?;
    structure_alone(job, solid, &meshed, |structure| {
        follow_heat(&meshed, structure, what, watch)
    })
}
