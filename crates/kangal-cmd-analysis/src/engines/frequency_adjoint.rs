// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a natural frequency changes with the shape
//! (docs/design/adjoint.md, "Frequency").

use super::adjoint::{one_solid, Sought};
use super::{elastic, BodyOf, Job};
use crate::analysis_bodies::mesh_with_groups;
use crate::analysis_case::{mesh_spec, restraints};
use crate::analysis_standing::refuse_standing;
use kangal_analysis::adjoint::follow_frequency;
use kangal_analysis::{AnalysisError, FrequencyCase, Watch};
use kangal_field::Sensitivity;

pub(super) fn sensitivity(
    job: &Job,
    bodies: &[BodyOf],
    sought: Sought,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    let solid = one_solid(job, bodies)?;
    let Sought::Frequency(number) = sought else {
        return Err(AnalysisError::BadInput("the result to follow"));
    };
    refuse_standing(job.study)?;
    let own = job.material()?;
    let case = FrequencyCase {
        solid: &solid.solid,
        material: elastic(&own),
        density: own.density,
        mesh: mesh_spec(
            &mesh_with_groups(job.a, job.a.mesh_of(job.study)),
            solid,
            job.source,
        ),
        restraints: restraints(job.a, job.study, solid)?,
        modes: number,
    };
    let meshed = kangal_analysis::mesh(case.solid, &case.mesh, watch)?;
    follow_frequency(&meshed, &case, number, watch)
}
