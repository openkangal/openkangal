// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a result of a static case, or the load factor of a buckling case,
//! changes with the shape (docs/design/adjoint.md, "Static", "Joined bodies"
//! and "Heat into static"): the case as [`super::static_case`] makes it. The
//! temperatures of a steady study of heat are followed back into that.

use super::adjoint::{one_solid, Sought};
use super::heat::structure_alone;
use super::{elastic, BodyOf, Job};
use crate::analysis::{
    ItemId, Study, StudyKind, FLOW_PUSH, HARDEST_PUSH, LOADED, MEAN_PUSH, TEMPERATURE,
};
use crate::analysis_bodies::{is_structure, mesh_with_groups};
use crate::analysis_body_meshes::{BodyMeshes, Kept};
use crate::analysis_case::{loads, mesh_spec, restraints};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_standing::refuse_standing;
use crate::analysis_structure::case_of;
use crate::commands::study_feeds::ROOM;
use kangal_analysis::adjoint::{follow, follow_joined, Followed, HeatedBy};
use kangal_analysis::{AnalysisError, Meshed, StaticCase, Watch};
use kangal_field::Sensitivity;

pub(super) fn sensitivity(
    job: &Job,
    bodies: &[BodyOf],
    sought: Sought,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    on_mesh_of(job, job.study, bodies, sought, watch)
}

/// The load factor belongs to the static case the study goes on from, on the
/// mesh of the study.
pub(super) fn of_buckling(
    job: &Job,
    bodies: &[BodyOf],
    sought: Sought,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    let from: Option<ItemId> = job.study.input(LOADED).map(|i| i.from);
    let state = from.and_then(|id| job.a.study(id));
    let state = state.ok_or(super::loaded::UNLINKED)?;
    on_mesh_of(&job.about(state), job.study, bodies, sought, watch)
}

/// The names of the results in the words of the engine.
fn followed(sought: Sought) -> Option<Followed> {
    Some(match sought {
        Sought::Stress => Followed::Stress,
        Sought::StressNear { at, radius } => Followed::StressNear { at, radius },
        Sought::Displacement(at) => Followed::Displacement(at),
        Sought::Compliance => Followed::Compliance,
        Sought::Reaction { at, way } => Followed::Reaction { at, way },
        Sought::LoadFactor(number) => Followed::LoadFactor(number),
        _ => return None,
    })
}

/// The bodies that are joined, each on its own mesh.
fn joined(
    job: &Job,
    meshed_as: &Study,
    what: Followed,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    let mut meshes = BodyMeshes::new(job.a, job.source, &Kept::new());
    let mut case = case_of(job.a, job.study, job.source, meshes.plan(job.a, meshed_as)?)?;
    // Without their axes it would be another part than the one that was solved.
    job.place(&mut case.structure, &[], &job.materials(), &mut case.loads)?;
    let made = meshes.make(job.a, meshed_as, None, watch)?;
    let on: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
    follow_joined(&case.structure, &on, &case.loads, what, watch)
}

fn on_mesh_of(
    job: &Job,
    meshed_as: &Study,
    bodies: &[BodyOf],
    sought: Sought,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    let name = &job.study.name;
    let refuse = |why: &str| Err(AnalysisError::Condition(format!("{name} {why}")));
    if job.study.refine.is_some() {
        return refuse(
            "refines its mesh step by step, and the last mesh is not kept: switch that off and \
             give the size of the elements",
        );
    }
    let pushes = [MEAN_PUSH, HARDEST_PUSH, FLOW_PUSH];
    if pushes.iter().any(|p| job.study.input(p).is_some()) {
        return refuse(
            "takes the push of grains, a liquid or a flow: how that changes with the shape is not \
             computed yet",
        );
    }
    let Some(what) = followed(sought) else {
        return refuse("has no such result");
    };
    refuse_standing(job.study)?;
    if is_structure(job.a) {
        if job.study.input(TEMPERATURE).is_some() {
            return refuse(
                "takes temperatures on bodies that are kept apart: how those change with the \
                 shape is computed for one part by itself only",
            );
        }
        return joined(job, meshed_as, what, watch);
    }
    let solid = one_solid(job, bodies)?;
    let own = job.material()?;
    let case = StaticCase {
        solid: &solid.solid,
        material: elastic(&own),
        mesh: mesh_spec(
            &mesh_with_groups(job.a, job.a.mesh_of(meshed_as)),
            solid,
            job.source,
        ),
        restraints: restraints(job.a, job.study, solid)?,
        loads: loads(job.a, job.study, solid, &own)?,
    };
    let Some(fed) = job.study.input(TEMPERATURE) else {
        let meshed = kangal_analysis::mesh(case.solid, &case.mesh, watch)?;
        return follow(&meshed, &case, None, what, watch);
    };
    if fed.by_place {
        return refuse(
            "takes the stiffness of the temperature at each place: how that changes with the \
             shape is not computed yet",
        );
    }
    let from = job.a.study(fed.from);
    let from = from.ok_or(AnalysisError::BadInput("the study the temperatures are of"))?;
    if !matches!(from.kind, StudyKind::HeatSteady) || !from.inputs.is_empty() {
        return refuse(&format!(
            "takes its temperatures from {}, which goes over time or takes results of other \
             studies: how they change with the shape is not computed yet",
            from.name
        ));
    }
    if from.refine.is_some() {
        return refuse(&format!(
            "takes its temperatures from {}, which refines its mesh: switch that off there",
            from.name
        ));
    }
    let meshed = kangal_analysis::mesh(case.solid, &case.mesh, watch)?;
    let data = own.full_data();
    let free = fed.free_at.unwrap_or(ROOM) + ZERO_CELSIUS;
    let strain = |kelvin: f64| {
        let strain = data.thermal_strain_at(kelvin, free).map(|s| s[0]);
        strain.map_err(|e| format!("{}: {e}", own.name))
    };
    structure_alone(&job.about(from), solid, &meshed, |structure| {
        let heat = HeatedBy {
            structure,
            strain: &strain,
        };
        follow(&meshed, &case, Some(heat), what, watch)
    })
}
