// SPDX-License-Identifier: AGPL-3.0-or-later
//! Static study (docs/design/analysis-document.md, "Compute").

use super::detail;
use super::finer::{refine, words_of};
use super::loaded::single;
use super::made_of::MadeOf;
use super::temperatures::under;
use super::{elastic, on_faces, Computed, Job, OnMesh, Outcome, Parts};
use crate::analysis::{PassValue, StaticValues, Study, Values};
use crate::analysis_bodies::mesh_with_groups;
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::{loads, mesh_spec, restraints};
use crate::analysis_fields::Fields;
use crate::analysis_standing::needs_structure;
use crate::analysis_structure::{case_of, solved_bodies, StructureCase};
use crate::build::Shape;
use crate::joint_rating::joint_values;
use crate::point_holds;
use crate::values_by_place;
use kangal_analysis::structure::{self, JointResult, Load, LoadsOn, RefinedStructure, Structure};
use kangal_analysis::{
    AnalysisError, Meshed, Pass, Refined, Stage, StaticCase, StaticResult, Watch,
};

pub(super) struct StaticEngine;

impl OnMesh for StaticEngine {
    fn stages(&self, study: &Study) -> usize {
        study.refine.map_or(Stage::ALL.len() - 1, |r| {
            kangal_analysis::refine_stages(refine(r))
        })
    }

    fn refines_itself(&self) -> bool {
        true
    }

    /// It can move freely.
    fn refusal(&self, job: &Job, solid: &Shape) -> Option<AnalysisError> {
        if let Err(why) = detail::is_whole(job) {
            return Some(why);
        }
        // What holds at a point is looked at with the structure it makes.
        if job.study.is_let_free() || point_holds::any(job.study) {
            return None;
        }
        let held = match restraints(job.a, job.study, solid) {
            Ok(held) => held,
            Err(why) => return Some(why),
        };
        match kangal_analysis::free_motions(&solid.solid, &held) {
            0 => None,
            n => Some(AnalysisError::FreeToMove(n)),
        }
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let fed = job.temperatures().is_some() || job.is_pushed() || !job.brought.is_empty();
        if fed || detail::is_one(job) || needs_structure(job.study) {
            return fed_solid(job, solid, meshed, watch);
        }
        let own = job.material()?;
        let case = StaticCase {
            solid: &solid.solid,
            material: elastic(&own),
            mesh: mesh_spec(
                &mesh_with_groups(job.a, job.a.mesh_of(job.study)),
                solid,
                job.source,
            ),
            restraints: restraints(job.a, job.study, solid)?,
            loads: loads(job.a, job.study, solid, &own)?,
        };
        let (mut r, passes, mesh, notes) = match job.study.refine {
            Some(r) => {
                let found = kangal_analysis::compute_refined(meshed, &case, refine(r), watch)?;
                let Refined {
                    result,
                    passes,
                    mesh,
                    ending,
                } = found;
                let left = passes.last().and_then(|p| p.error);
                (result, passes, mesh, words_of(&ending, r, left))
            }
            None => {
                let result = kangal_analysis::compute_on(meshed, &case, watch)?;
                (result, Vec::new(), None, None)
            }
        };
        job.add_residual(&mut r, None, &[mesh.as_ref().unwrap_or(meshed)])?;
        Ok(Computed {
            values: static_values(job.study, &r, &[], &passes),
            elements: r.elements,
            fields: on_faces(
                Fields::of_static(r, job.parabolic()),
                &[mesh.as_ref().unwrap_or(meshed)],
            ),
            meshes: mesh.into_iter().collect(),
            parts: Parts {
                notes: notes.into_iter().collect(),
                ..Parts::default()
            },
        })
    }

    /// The mesh of each body follows its own settings; the order of the
    /// elements is the study's.
    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        detail::refuse_bodies(job)?;
        let mut case = case_of(job.a, job.study, job.source, meshes.plan(job.a, job.study)?)?;
        let ids: Vec<_> = case.bodies.iter().copied().map(Some).collect();
        case.loads.extend(job.push_loads(&ids)?);
        structure::check_structure(&case.structure, &case.loads)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let from = job.heated_meshes(meshes, watch)?;
        job.place(
            &mut case.structure,
            &from,
            &job.materials(),
            &mut case.loads,
        )?;
        let from: Vec<&Meshed> = from.iter().map(|m| &**m).collect();
        let loads = |on: &[&Meshed]| under(job, &case.loads, &from, on, &job.materials());
        let on: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let mut r = on_structure(job.study, &case.structure, &on, &loads, watch)?;
        if let Some(from) = job.printed_as() {
            let from = meshes.make(job.a, from, None, watch)?;
            let from: Vec<&Meshed> = from.iter().map(|m| &**m).collect();
            left_in(job, &mut r, Some(&from), &on)?;
        }
        of_structure(job, r, &case.structure, Some(&case), &on, &loads)
    }
}

/// A single solid with the temperatures of a study of heat, the push of
/// particles, or what only structures know: a structure of one body.
fn fed_solid(job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
    let (mut structure, mut own) = single(job, job.study, solid)?;
    own.extend(job.push_loads(&[None])?);
    let from = job.warmed_mesh();
    let material = [job.material()?];
    job.place(&mut structure, &job.warmed_from(), &material, &mut own)?;
    let cut = detail::Cut::of(job, solid)?;
    let loads = |on: &[&Meshed]| {
        let mut all = under(job, &own, &from, on, &material)?;
        if let Some(cut) = &cut {
            all.push(cut.load(on)?);
        }
        Ok(all)
    };
    let mut r = on_structure(job.study, &structure, &[meshed], &loads, watch)?;
    let told = match &cut {
        Some(cut) => cut.told(last(&r.meshes, &[meshed])[0], &r.result.field)?,
        None => Vec::new(),
    };
    left_in(job, &mut r, None, &[meshed])?;
    let mut out = of_structure(job, r, &structure, None, &[meshed], &loads)?;
    out.parts.notes.extend(told);
    Ok(out)
}

/// The bodies under `loads`, on finer meshes when `study` asks for them.
fn on_structure(
    study: &Study,
    structure: &Structure,
    on: &[&Meshed],
    loads: LoadsOn,
    watch: &mut Watch,
) -> Result<RefinedStructure, AnalysisError> {
    if let Some(r) = study.refine {
        return structure::compute_refined_structure(structure, on, loads, refine(r), watch);
    }
    let result = structure::compute_structure_on(structure, on, &loads(on)?, watch)?;
    Ok(RefinedStructure {
        result,
        passes: Vec::new(),
        meshes: Vec::new(),
        ending: None,
    })
}

/// The meshes a result stands on that was begun on `on` and `refined` since.
fn last<'m>(refined: &'m [Meshed], on: &[&'m Meshed]) -> Vec<&'m Meshed> {
    match refined.is_empty() {
        true => on.to_vec(),
        false => refined.iter().collect(),
    }
}

/// Adds the residual stresses that go in; `from` as in `add_residual`.
fn left_in(
    job: &Job,
    r: &mut RefinedStructure,
    from: Option<&[&Meshed]>,
    on: &[&Meshed],
) -> Result<(), AnalysisError> {
    job.add_residual(&mut r.result.field, from, &last(&r.meshes, on))
}

/// The strain the temperatures of `loads` give the material, at the nodes of
/// all bodies one after the other.
fn strain_of(loads: &[Load]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for load in loads {
        let Load::Warmed { strain } = load else {
            continue;
        };
        out.resize(strain.iter().map(Vec::len).sum(), 0.0);
        let all = strain.iter().flatten();
        out.iter_mut().zip(all).for_each(|(sum, e)| *sum += e);
    }
    out
}

/// `on` are the meshes it was begun with; `case`: of several bodies.
fn of_structure(
    job: &Job,
    refined: RefinedStructure,
    structure: &Structure,
    case: Option<&StructureCase>,
    on: &[&Meshed],
    loads: LoadsOn,
) -> Outcome {
    let r = refined.result;
    let last = last(&refined.meshes, on);
    let materials = match case {
        Some(_) => job.materials(),
        None => vec![job.material()?],
    };
    let reserve = job.reserve(
        structure,
        &materials,
        &last,
        (&r.field.von_mises, &r.field.stress),
    )?;
    let MadeOf {
        reserve,
        least,
        notes: made_of,
    } = job.judge_made_of(structure, &materials, &last, &r.field, reserve)?;
    let mut values = static_values(job.study, &r.field, &r.joints, &refined.passes);
    if let Values::Static(v) = &mut values {
        v.safety = least;
    }
    let free_strain = match job.is_warmed_as_a_load() {
        true => strain_of(&loads(&last)?),
        false => Vec::new(),
    };
    let elements = r.field.elements;
    let mut notes = r.notes.clone();
    notes.extend(values_by_place::told(&loads(&last)?, &last)?);
    notes.extend(values_by_place::holes_told(structure, &last)?);
    let ended = refined.ending.as_ref().zip(job.study.refine);
    let ended = ended.and_then(|(ending, asked)| words_of(ending, asked, r.field.error));
    notes.extend(ended);
    notes.extend(made_of);
    let parts = Parts {
        bodies: solved_bodies(case.map_or(&[][..], |c| c.bodies.as_slice()), &r.bodies),
        joints: case.map_or_else(Vec::new, |c| joint_values(job, c, &r)),
        notes,
    };
    let mut fields = on_faces(Fields::of_static(r.field, job.parabolic()), &last);
    if let Some(step) = fields.steps.first_mut() {
        step.reserve = reserve.unwrap_or_default();
        step.free_strain = free_strain;
    }
    Ok(Computed {
        values,
        elements,
        parts,
        fields,
        meshes: refined.meshes,
    })
}

/// The answer of a slice, drawn as bodies.
pub(super) fn sliced_result(
    job: &Job,
    r: structure::StructureResult,
    case: Option<&StructureCase>,
) -> Computed {
    let parts = Parts {
        bodies: solved_bodies(case.map_or(&[][..], |c| c.bodies.as_slice()), &r.bodies),
        joints: case.map_or_else(Vec::new, |c| joint_values(job, c, &r)),
        notes: r.notes,
    };
    Computed {
        values: static_values(job.study, &r.field, &r.joints, &[]),
        elements: r.field.elements,
        parts,
        fields: Fields::of_static(r.field, false),
        meshes: Vec::new(),
    }
}

/// The numbers of a static case; `passes` are the meshes of its refinement,
/// `joints` what the joints of its structure carry.
fn static_values(
    study: &Study,
    r: &StaticResult,
    joints: &[JointResult],
    passes: &[Pass],
) -> Values {
    let (reactions, reaction) = point_holds::reactions(study, r, joints);
    Values::Static(StaticValues {
        max_displacement: r.max_displacement.value,
        max_displacement_at: r.max_displacement.at.into(),
        max_von_mises: r.max_von_mises.value,
        max_von_mises_at: r.max_von_mises.at.into(),
        // N.mm to J.
        energy: Some(r.energy / 1000.0),
        reaction: reaction.into(),
        reactions,
        applied: Some(r.applied.into()),
        error: r.error,
        passes: (passes.iter())
            .map(|p| PassValue {
                elements: p.elements,
                error: p.error,
                max_displacement: p.max_displacement,
                max_von_mises: p.max_von_mises,
            })
            .collect(),
        safety: None,
    })
}
