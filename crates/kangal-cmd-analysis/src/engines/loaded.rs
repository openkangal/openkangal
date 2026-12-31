// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies about the state a static case brings a part into
//! (docs/design/study-kinds.md, "Under load"): Buckling study, and Natural Frequencies
//! study with loads. The state is worked out again from the static case, on
//! the same meshes. A single solid is a structure of one body.

use super::by_place::same_places;
use super::finer::Place;
use super::temperatures::under;
use super::{elastic, on_faces, Computed, Job, OnMesh, Outcome, Parts};
use crate::analysis::{
    BucklingValues, FactorValue, Item, ItemId, Study, StudyKind, Values, LOADED,
};
use crate::analysis_bodies::mesh_with_groups;
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::{faces, load_on, mesh_spec, narrow, restraints_of};
use crate::analysis_fields::Fields;
use crate::analysis_standing::{closed_room, floating, mass_of, on_edges};
use crate::analysis_state::face_of;
use crate::analysis_structure::{case_of, solved_bodies};
use crate::build::Shape;
use crate::force_pair;
use crate::point_holds;
use crate::values_by_place;
use kangal_analysis::finer::{Followed, Judged};
use kangal_analysis::structure::{
    self, Body, BodyFace, BucklingCase, BucklingResult, Load, Restraint, Structure, StructureModes,
};
use kangal_analysis::{Action, AnalysisError, Meshed, Watch};
use std::sync::Arc;

impl Job<'_> {
    /// The static case it is about the state of.
    pub(crate) fn loaded(&self) -> Option<&Study> {
        let fed = self.fed.iter().find(|f| f.input.what == LOADED)?;
        self.a.study(fed.input.from)
    }
}

/// The single `solid` as `study` holds and loads it.
pub(crate) fn single<'s>(
    job: &Job,
    study: &Study,
    solid: &'s Shape,
) -> Result<(Structure<'s>, Vec<Load>), AnalysisError> {
    let own = job.material()?;
    let on = |faces: Vec<usize>| -> Vec<BodyFace> {
        let of = |face| BodyFace { body: 0, face };
        faces.into_iter().map(of).collect()
    };
    let held = restraints_of(job.a, point_holds::on_faces(study), solid)?.into_iter();
    let supports = |l: &Item<crate::analysis::Load>| job.a.with_groups(&l.supports, &l.groups);
    let carried = |l| mass_of(l, on(faces(solid, &supports(l))));
    let structure = Structure {
        bodies: vec![Body {
            name: own.name.clone(),
            solid: &solid.solid,
            material: elastic(&own),
            by_place: None,
            density: Some(own.density),
            expansion: Some(own.thermal_expansion),
            mesh: mesh_spec(
                &mesh_with_groups(job.a, job.a.mesh_of(study)),
                solid,
                job.source,
            ),
        }],
        joints: point_holds::joints(study, |r| {
            let supports = job.a.with_groups(&r.supports, &r.groups);
            let whole = on(faces(solid, &supports));
            ((!whole.is_empty()).then_some(solid), supports, whole)
        })?,
        restraints: held
            .map(|r| Restraint {
                hold: r.hold,
                faces: on(r.faces),
                narrow: r.narrow.into_iter().map(|n| (0, n)).collect(),
            })
            .collect(),
        masses: study.loads.iter().filter_map(carried).collect(),
        floating: floating(study),
    };
    let mut loads = Vec::with_capacity(study.loads.len());
    for l in study.acting_loads() {
        let supports = supports(l);
        let pair = force_pair::loads(l, &supports, |s| {
            let face = face_of(solid, s)?;
            Some((BodyFace { body: 0, face }, solid))
        })?;
        if !pair.is_empty() {
            loads.extend(pair);
            continue;
        }
        let spread = values_by_place::load(l, &supports, |s| {
            let face = face_of(solid, s)?;
            Some((BodyFace { body: 0, face }, solid))
        })?;
        if let Some(spread) = spread {
            loads.push(spread);
            continue;
        }
        let edges = narrow(solid, &supports).into_iter().map(|n| (0, n));
        let round = on(faces(solid, &supports));
        if let Some(room) = closed_room(l, &round) {
            loads.push(Load::Room(Arc::new(room)));
            continue;
        }
        let whole = !round.is_empty();
        if let Some(load) = on_edges(l, edges.collect(), whole)? {
            loads.push(Load::Edges(load));
        } else if let Some(load) = load_on(l, &supports, solid, &own)? {
            loads.push(of_structure(load));
        }
    }
    Ok((structure, loads))
}

/// A load of the single solid as one of a structure.
fn of_structure(l: kangal_analysis::Load) -> Load {
    match l.action {
        Action::Gravity { pull, .. } => Load::Gravity { pull },
        Action::Spin {
            point,
            direction,
            speed,
            spin_up,
            ..
        } => Load::Spin {
            point,
            direction,
            speed,
            spin_up,
        },
        Action::Heat { rise, .. } => Load::Heat {
            rise,
            bodies: Vec::new(),
        },
        action => Load::Faces {
            action,
            faces: (l.faces.into_iter())
                .map(|face| BodyFace { body: 0, face })
                .collect(),
        },
    }
}

/// The single `solid` in the state of `loaded`, with its temperatures.
pub(crate) fn single_under<'s>(
    job: &Job,
    loaded: &Study,
    solid: &'s Shape,
    meshed: &Meshed,
) -> Result<(Structure<'s>, Vec<Load>), AnalysisError> {
    let (mut stands, mut loads) = single(job, loaded, solid)?;
    let own = [job.material()?];
    job.place(&mut stands, &job.warmed_from(), &own, &mut loads)?;
    let loads = under(job, &loads, &job.warmed_mesh(), &[meshed], &own)?;
    Ok((stands, loads))
}

/// The loads of the static case of several bodies with its temperatures, on
/// the meshes `on`; `stands` takes the temperatures of the place.
pub(crate) fn loads_under(
    job: &Job,
    stands: &mut Structure,
    loads: &[Load],
    on: &[&Meshed],
    meshes: &mut BodyMeshes,
    watch: &mut Watch,
) -> Result<Vec<Load>, AnalysisError> {
    let from = job.heated_meshes(meshes, watch)?;
    let own = job.materials();
    let mut loads = loads.to_vec();
    job.place(stands, &from, &own, &mut loads)?;
    let from: Vec<&Meshed> = from.iter().map(|m| &**m).collect();
    under(job, &loads, &from, on, &own)
}

/// The modes of the single `solid` under the loads of `loaded`.
pub(super) fn modes_of_solid(
    job: &Job,
    loaded: &Study,
    solid: &Shape,
    meshed: &Meshed,
    modes: usize,
    watch: &mut Watch,
) -> Result<StructureModes, AnalysisError> {
    let (stands, loads) = single_under(job, loaded, solid, meshed)?;
    let (mut vibrates, _) = single(job, job.study, solid)?;
    same_places(&stands, &mut vibrates);
    modes_under(&stands, &loads, &vibrates, &[meshed], modes, watch)
}

/// The modes of `vibrates` in the state `loads` bring `stands` into: both
/// are the same bodies, each held as its study says.
pub(super) fn modes_under(
    stands: &Structure,
    loads: &[Load],
    vibrates: &Structure,
    meshed: &[&Meshed],
    modes: usize,
    watch: &mut Watch,
) -> Result<StructureModes, AnalysisError> {
    let state = structure::compute_structure_on(stands, meshed, loads, watch)?;
    structure::compute_loaded_modes_on(vibrates, meshed, loads, &state, modes, watch)
}

pub(super) struct BucklingEngine;

/// What of the state goes on to the study.
pub(crate) const UNLINKED: AnalysisError = AnalysisError::BadInput("the static case it is about");

fn case(kind: StudyKind, growing: Vec<Load>) -> BucklingCase {
    let (factors, turned) = match kind {
        StudyKind::Buckling { factors, turned } => (factors, turned),
        _ => (StudyKind::FACTORS, false),
    };
    BucklingCase {
        growing,
        positive: factors,
        negative: if turned { factors } else { 0 },
        ..BucklingCase::default()
    }
}

impl OnMesh for BucklingEngine {
    /// The state is a static solution of its own.
    fn stages(&self, _study: &Study) -> usize {
        3
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let (structure, loads) = single_under(job, job.loaded().ok_or(UNLINKED)?, solid, meshed)?;
        let case = case(job.study.kind, loads);
        let r = structure::compute_buckling_on(&structure, &[meshed], &case, watch)?;
        Ok(computed(job, r, &[], &[meshed]))
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let loaded = job.loaded().ok_or(UNLINKED)?;
        let mut of = case_of(job.a, loaded, job.source, meshes.plan(job.a, job.study)?)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let on: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let loads = loads_under(job, &mut of.structure, &of.loads, &on, meshes, watch)?;
        let case = case(job.study.kind, loads);
        let r = structure::compute_buckling_on(&of.structure, &on, &case, watch)?;
        Ok(computed(job, r, &of.bodies, &on))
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
            // The higher ones say nothing of when it gives way.
            Values::Buckling(v) => {
                let up = v.factors.iter().map(|f| f.factor).find(|f| *f > 0.0);
                up.into_iter().map(Followed::itself).collect()
            }
            _ => Vec::new(),
        };
        Ok(Judged {
            errors: job.shapes_off(on, out, watch)?,
            followed,
        })
    }
}

/// `on` are the meshes of the bodies.
fn computed(job: &Job, r: BucklingResult, bodies: &[ItemId], on: &[&Meshed]) -> Computed {
    let factors = r.factors.iter().map(|f| FactorValue {
        factor: f.factor,
        remainder: f.remainder,
    });
    let values = Values::Buckling(BucklingValues {
        factors: factors.collect(),
        max_von_mises: r.stress,
        complete: r.complete,
    });
    let shapes = r.factors.into_iter().map(|f| (f.factor, f.shape));
    let fields = Fields {
        skin: Arc::new(crate::analysis_fields::Skin {
            nodes: r.shape.nodes,
            triangles: r.shape.skin,
            parabolic: job.parabolic(),
            faces: Vec::new(),
        }),
        steps: Fields::shapes(shapes),
    };
    Computed {
        values,
        elements: r.shape.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(bodies, &r.shape.bodies),
            joints: Vec::new(),
            notes: r.notes,
        },
        fields: on_faces(fields, on),
    }
}
