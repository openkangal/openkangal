// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies on a slice of the bodies instead of their volume
//! (docs/design/slices.md, "In the window"). What the document says becomes
//! the same structure as for whole bodies, so conditions mean the same; the
//! slice engines compute it, and its answer goes the way of any other.

use super::static_case::sliced_result;
use super::temperatures::{chosen, free_strain};
use super::{heat, BodyOf, Job, OnBodies, Outcome};
use crate::analysis::{Slice, SliceWay, Study, StudyKind};
use crate::analysis_bodies::{grain_of, is_structure, mesh_of_body, mesh_with_groups, taking};
use crate::analysis_body_meshes::plan;
use crate::analysis_case::mesh_spec_of;
use crate::analysis_structure::{case_of, StructureCase};
use crate::commands::study_feeds::ROOM;
use kangal_analysis::slice::{compute_slice, section, Section, SliceSpec};
use kangal_analysis::structure::Structure;
use kangal_analysis::{AnalysisError, MeshSpec, Watch};
use kangal_matdata::Property;

pub(super) struct SliceEngine;

fn refused<T>(why: &str) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(why.into()))
}

fn way(slice: &Slice) -> kangal_analysis::slice::SliceWay {
    use kangal_analysis::slice::SliceWay as Way;
    match slice.way {
        SliceWay::FlatStress => Way::FlatStress,
        SliceWay::FlatStrain => Way::FlatStrain,
        SliceWay::FlatEnds => Way::FlatEnds,
        SliceWay::Round => Way::Round,
    }
}

/// The settings of the mesh of each body.
fn sizes(job: &Job, bodies: &[BodyOf]) -> Vec<MeshSpec> {
    if !is_structure(job.a) {
        let own = mesh_with_groups(job.a, job.a.mesh_of(job.study));
        let of = |b: &BodyOf| mesh_spec_of(job.a, job.study, &own, b.solid, job.source);
        return bodies.iter().map(of).collect();
    }
    let on = taking(job.a, job.source).into_iter();
    on.map(|t| {
        let mesh = mesh_of_body(job.a, job.study, t.entry);
        mesh_spec_of(job.a, job.study, &mesh, t.solid, job.source)
    })
    .collect()
}

/// The bodies of the study cut and meshed.
fn cut(job: &Job, slice: &Slice, bodies: &[BodyOf]) -> Result<Section, AnalysisError> {
    let spec = SliceSpec {
        way: way(slice),
        toward: slice.toward.into(),
        point: slice.point.into(),
        off_middle: slice.off_middle,
        depth: slice.depth.filter(|_| slice.way.has_depth()),
        sizes: sizes(job, bodies),
    };
    let solids: Vec<_> = bodies.iter().map(|b| (b.name, &b.solid.solid)).collect();
    section(&solids, &spec)
}

/// The free strain of the temperatures that go in, at the six nodes of each
/// triangle.
fn warmed(
    job: &Job,
    bodies: &[BodyOf],
    section: &Section,
) -> Result<Option<Vec<[f64; 6]>>, AnalysisError> {
    let Some(fed) = job.temperatures() else {
        return Ok(None);
    };
    if fed.input.by_place {
        return refused(
            "a slice takes one stiffness for each body: let the material not follow the \
             temperature of the place, or compute the whole bodies",
        );
    }
    let kelvin = chosen(fed)?;
    let kelvin = section.read(&section.shown(), &fed.fields.skin.nodes, &kelvin)?;
    let materials: Vec<_> = bodies.iter().filter_map(|b| b.material.clone()).collect();
    if materials.len() != bodies.len() {
        return Err(AnalysisError::BadInput("the material"));
    }
    let free = fed.input.free_at.unwrap_or(ROOM);
    let all = kelvin.into_iter().zip(&section.mesh.bodies);
    let of = |(own, body): ([f64; 6], &u32)| {
        let mut out = [0.0; 6];
        for (strain, kelvin) in out.iter_mut().zip(own) {
            *strain = free_strain(&materials, *body as usize, kelvin, free)
                .map_err(AnalysisError::Condition)?;
        }
        Ok(out)
    };
    all.map(of).collect::<Result<_, AnalysisError>>().map(Some)
}

/// Refuses materials whose stiffness has directions: a slice has one for each
/// body. The usual study says that it evens them out; here nothing is evened.
fn need_even(job: &Job, bodies: &[BodyOf]) -> Result<(), AnalysisError> {
    let on = taking(job.a, job.source);
    let laid = |t: &crate::analysis_bodies::Taking| {
        grain_of(job.a, job.study, job.source, t.entry).is_some()
    };
    if is_structure(job.a) && on.iter().any(laid) {
        return refused(
            "a material with axes of its own needs the whole bodies; a slice of it is not computed \
             yet",
        );
    }
    let turned = bodies.iter().find(|b| {
        let own = b.material.as_ref().map(|m| m.full_data());
        own.is_some_and(|d| d.is_directional(Property::Elasticity))
    });
    match turned {
        Some(b) => refused(&format!(
            "{}: its material is stiffer in some directions, which a slice does not take yet",
            b.name
        )),
        None => Ok(()),
    }
}

fn strength(job: &Job, slice: &Slice, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
    need_even(job, bodies)?;
    if job.study.loads.iter().any(|l| l.what.is_of_body()) {
        return refused("plies, bars and coats need the whole bodies: a slice does not know them");
    }
    if !job.brought.is_empty() {
        return refused("what another analysis brings needs the whole bodies");
    }
    let of_heat = |f: &super::Fed| f.input.what == crate::analysis::TEMPERATURE;
    if !job.fed.iter().all(of_heat) {
        return refused("a slice takes the temperatures of a study of heat and nothing else");
    }
    // The triangles have no pressure of their own, as such a body needs.
    let locks = |b: &&BodyOf| {
        let own = b.material.as_ref();
        own.is_some_and(|m| super::elastic(m).keeps_volume())
    };
    if let Some(b) = bodies.iter().find(locks) {
        if slice.way != SliceWay::FlatStress {
            return refused(&format!(
                "{}: a material that keeps its volume needs the whole body",
                b.name
            ));
        }
    }
    let several: Option<StructureCase>;
    let single;
    let (structure, loads): (&Structure, &[_]) = if is_structure(job.a) {
        let plan = plan(job.a, job.study, job.source)?;
        several = Some(case_of(job.a, job.study, job.source, &plan)?);
        match &several {
            Some(c) => (&c.structure, c.loads.as_slice()),
            None => return Err(AnalysisError::BadInput("the bodies")),
        }
    } else {
        several = None;
        single = super::loaded::single(job, job.study, bodies[0].solid)?;
        (&single.0, single.1.as_slice())
    };
    let section = cut(job, slice, bodies)?;
    let grown = warmed(job, bodies, &section)?;
    let r = compute_slice(structure, loads, way(slice), &section, grown, watch)?;
    Ok(sliced_result(job, r, several.as_ref()))
}

impl OnBodies for SliceEngine {
    fn stages(&self, _study: &Study) -> usize {
        2
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let Some(slice) = &job.study.slice else {
            return Err(AnalysisError::BadInput("the slice"));
        };
        if bodies.is_empty() {
            return Err(AnalysisError::BadInput("the bodies of the slice"));
        }
        match job.study.kind {
            StudyKind::Static => strength(job, slice, bodies, watch),
            StudyKind::HeatSteady | StudyKind::HeatOverTime(_) => {
                heat::on_slice(job, &cut(job, slice, bodies)?, bodies, watch)
            }
            _ => refused("this kind of study is not computed on a slice yet"),
        }
    }
}
