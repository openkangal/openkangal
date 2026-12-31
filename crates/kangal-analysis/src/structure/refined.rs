// SPDX-License-Identifier: AGPL-3.0-or-later
//! A static case of a structure on meshes made finer where its error is
//! large (docs/design/analysis-options.md, "Refinement"). The error is that
//! of all bodies together, so one that carries little keeps its coarse mesh.

use super::by_place::laws;
use super::floating::with_inertia;
use super::loads::{body_loads, BodyLoad};
use super::{compute_structure_on, Load, Structure, StructureResult};
use crate::finer::{compute_finer, Ending, Judged, ToMesh};
use crate::refine::{Pass, Refine};
use crate::{AnalysisError, Meshed, Watch};
use kangal_fe::error::ErrorEstimate;
use kangal_field::Mesh;

/// The loads on the meshes of the bodies: temperatures are given at their
/// nodes, so they change with them.
pub type LoadsOn<'a> = &'a dyn Fn(&[&Meshed]) -> Result<Vec<Load>, AnalysisError>;

/// What a refinement ended with.
pub struct RefinedStructure {
    pub result: StructureResult,
    /// Each mesh with what it gave.
    pub passes: Vec<Pass>,
    /// The last meshes of the bodies; empty when the first were good enough.
    pub meshes: Vec<Meshed>,
    /// Why there was no further one; `None`: none was asked for.
    pub ending: Option<Ending>,
}

/// Computes `structure` on `meshed`, then on finer meshes until `refine` is
/// satisfied. Meshes that would be too large end it with what there is.
pub fn compute_refined_structure(
    structure: &Structure,
    meshed: &[&Meshed],
    loads: LoadsOn,
    refine: Refine,
    watch: &mut Watch,
) -> Result<RefinedStructure, AnalysisError> {
    let bodies: Vec<ToMesh> = (structure.bodies.iter())
        .map(|b| ToMesh {
            solid: b.solid,
            spec: &b.mesh,
        })
        .collect();
    let mut passes = Vec::new();
    let mut run = |on: &[&Meshed], watch: &mut Watch| {
        let acting = loads(on)?;
        let result = compute_structure_on(structure, on, &acting, watch)?;
        let errors = errors(structure, on, &acting, &result, watch)?;
        passes.push(Pass::of(&result.field));
        let judged = Judged {
            errors,
            followed: vec![refine.follows(&result.field)],
        };
        Ok((result, judged))
    };
    let found = compute_finer(&bodies, meshed, refine, watch, &mut run)?;
    Ok(RefinedStructure {
        result: found.result,
        passes,
        meshes: found.meshes,
        ending: Some(found.ending),
    })
}

/// The estimated error of each body.
fn errors(
    structure: &Structure,
    on: &[&Meshed],
    loads: &[Load],
    result: &StructureResult,
    watch: &Watch,
) -> Result<Option<Vec<ErrorEstimate>>, AnalysisError> {
    let meshes: Vec<Mesh> = on.iter().map(|m| (*m.mesh).clone()).collect();
    let (loads, _) = with_inertia(structure, &meshes, loads)?;
    let loads: Vec<BodyLoad> = body_loads(structure, &meshes, &loads)?;
    let laws = laws(structure, on)?;
    let of = |(b, load): (usize, &BodyLoad)| {
        let own = &result.field.displacement[result.bodies[b].nodes.clone()];
        let u: Vec<f64> = own.iter().flat_map(|d| d.to_array()).collect();
        match &laws[b] {
            Some(law) => law.error(&meshes[b], &u, &watch.stopped).ok(),
            None => load.error(structure.bodies[b].material, &meshes[b], &u, &watch.stopped),
        }
    };
    Ok(loads.iter().enumerate().map(of).collect())
}
