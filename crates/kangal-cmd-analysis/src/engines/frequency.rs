// SPDX-License-Identifier: AGPL-3.0-or-later
//! Natural Frequencies study (docs/design/analysis-document.md, "Frequency case").

use super::by_place::same_places;
use super::finer::Place;
use super::loaded::{loads_under, modes_of_solid, modes_under, single};
use super::{elastic, on_faces, Computed, Job, OnMesh, Outcome, Parts};
use crate::analysis::{
    FrequencyValues, Item, ItemId, ModeValue, Restraint, Study, StudyKind, Values, LOADED,
};
use crate::analysis_bodies::mesh_with_groups;
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::{mesh_spec, restraints};
use crate::analysis_fields::Fields;
use crate::analysis_standing::needs_structure;
use crate::analysis_structure::{case_of, solved_bodies};
use crate::build::Shape;
use kangal_analysis::finer::{Followed, Judged};
use kangal_analysis::structure::{self, StructureModes};
use kangal_analysis::{AnalysisError, FrequencyCase, FrequencyResult, Meshed, Watch};

pub(super) struct FrequencyEngine;

/// The modes asked for.
fn modes(job: &Job) -> usize {
    match job.study.kind {
        StudyKind::Frequency { modes } => modes,
        _ => StudyKind::MODES,
    }
}

impl OnMesh for FrequencyEngine {
    /// Loads take a static solution first.
    fn stages(&self, study: &Study) -> usize {
        match study.input(LOADED) {
            Some(_) => 3,
            None => 1,
        }
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let own = job.material()?;
        // Without them the table of the modes has fewer columns.
        let turning = |r: &FrequencyResult| {
            kangal_analysis::turning_shares(meshed, &[own.density], &r.modes).unwrap_or_default()
        };
        if let Some(loaded) = job.loaded() {
            let r = modes_of_solid(job, loaded, solid, meshed, modes(job), watch)?;
            let turning = match needs_structure(job.study) {
                true => Vec::new(),
                false => turning(&r.field),
            };
            return Ok(computed(job, &turning, r, &[], &[meshed]));
        }
        let springy = |r: &Item<Restraint>| matches!(r.what, Restraint::Elastic { .. });
        if needs_structure(job.study) || job.study.restraints.iter().any(springy) {
            let (mut vibrates, _) = single(job, job.study, solid)?;
            let own = [job.material()?];
            job.place(&mut vibrates, &[], &own, &mut Vec::new())?;
            let r = structure::compute_structure_modes_on(&vibrates, &[meshed], modes(job), watch)?;
            let turning = match vibrates.masses.is_empty() {
                true => turning(&r.field),
                // The shares are of the inertia of the mesh alone.
                false => Vec::new(),
            };
            return Ok(computed(job, &turning, r, &[], &[meshed]));
        }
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
            modes: modes(job),
        };
        let r = kangal_analysis::compute_frequency(meshed, &case, watch)?;
        let parts = Parts {
            notes: r.note_of_free().into_iter().collect(),
            ..Parts::default()
        };
        Ok(Computed {
            values: frequency_values(&r, &turning(&r)),
            elements: r.elements,
            fields: on_faces(Fields::of_modes(r, job.parabolic()), &[meshed]),
            meshes: Vec::new(),
            parts,
        })
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let mut case = case_of(job.a, job.study, job.source, meshes.plan(job.a, job.study)?)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let on: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let r = match job.loaded() {
            Some(loaded) => {
                let mut state = case_of(job.a, loaded, job.source, meshes.plan(job.a, job.study)?)?;
                let loads =
                    loads_under(job, &mut state.structure, &state.loads, &on, meshes, watch)?;
                same_places(&state.structure, &mut case.structure);
                modes_under(
                    &state.structure,
                    &loads,
                    &case.structure,
                    &on,
                    modes(job),
                    watch,
                )?
            }
            None => {
                job.place(&mut case.structure, &[], &job.materials(), &mut Vec::new())?;
                structure::compute_structure_modes_on(&case.structure, &on, modes(job), watch)?
            }
        };
        Ok(computed(job, &[], r, &case.bodies, &on))
    }

    fn judge(
        &self,
        job: &Job,
        _place: Place,
        on: &[&Meshed],
        out: &Computed,
        watch: &mut Watch,
    ) -> Result<Judged, AnalysisError> {
        let followed = match &out.values {
            Values::Frequency(v) => v
                .modes
                .iter()
                .map(|m| Followed::itself(m.frequency))
                .collect(),
            _ => Vec::new(),
        };
        Ok(Judged {
            errors: job.shapes_off(on, out, watch)?,
            followed,
        })
    }
}

/// `on` are the meshes of the bodies.
fn computed(
    job: &Job,
    turning: &[[f64; 3]],
    r: StructureModes,
    bodies: &[ItemId],
    on: &[&Meshed],
) -> Computed {
    Computed {
        values: frequency_values(&r.field, turning),
        elements: r.field.elements,
        parts: Parts {
            bodies: solved_bodies(bodies, &r.bodies),
            joints: Vec::new(),
            notes: r.notes,
        },
        fields: on_faces(Fields::of_modes(r.field, job.parabolic()), on),
        meshes: Vec::new(),
    }
}

/// The numbers of a frequency case; `turning` are the shares of the moments
/// of inertia, where they are known.
fn frequency_values(r: &FrequencyResult, turning: &[[f64; 3]]) -> Values {
    let mode = |(i, m): (usize, &kangal_analysis::Mode)| ModeValue {
        frequency: m.frequency,
        participation: m.participation,
        turning: turning.get(i).copied(),
    };
    Values::Frequency(FrequencyValues {
        mass: r.mass,
        modes: r.modes.iter().enumerate().map(mode).collect(),
    })
}
