// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls of a body: their mesh and what they are made of.

use super::bends;
use super::chosen::{chosen, refuse_chosen};
use super::plies::Plies;
use crate::analysis::{FormCell, Settings};
use crate::analysis_bodies::{is_structure, mesh_of_body, mesh_with_groups, taking};
use crate::analysis_case::mesh_spec;
use crate::engines::{elastic, BodyOf, Job};
use kangal_analysis::thin::{mesh_walls, Cells, Thin, ThinMesh, Wall};
use kangal_analysis::{AnalysisError, MeshSpec, Watch};

pub(in crate::forms) struct BodyWalls {
    pub(in crate::forms) mesh: ThinMesh,
    pub(in crate::forms) wall: Wall,
    /// kg/m³; plies have their own.
    pub(in crate::forms) density: f64,
    /// The plies the walls come from.
    pub(in crate::forms) plies: Option<Plies>,
}

/// The sizes of the mesh of `body` in the study.
pub(in crate::forms) fn sizes(job: &Job, body: &BodyOf) -> MeshSpec {
    let own = is_structure(job.a)
        .then(|| taking(job.a, job.source))
        .and_then(|all| {
            all.into_iter()
                .find(|t| Some(t.entry.id) == body.id)
                .map(|t| mesh_of_body(job.a, job.study, t.entry))
        });
    let mesh = own.unwrap_or_else(|| mesh_with_groups(job.a, job.a.mesh_of(job.study)));
    mesh_spec(&mesh, body.solid, job.source)
}

/// The walls of each body, a row for each.
pub(in crate::forms) fn wall_table<'a>(
    all: impl Iterator<Item = (&'a BodyOf<'a>, &'a ThinMesh)>,
) -> Vec<Vec<FormCell>> {
    let row = |(body, mesh): (&BodyOf, &ThinMesh)| {
        let own = mesh.thicknesses();
        let thinnest = own.iter().copied().fold(f64::INFINITY, f64::min);
        let thickest = own.iter().copied().fold(0.0, kangal_field::larger);
        vec![
            FormCell::from(body.name.to_owned()),
            thinnest.into(),
            thickest.into(),
            (mesh.cells().len() as f64).into(),
            (100.0 * mesh.volume()).into(),
        ]
    };
    all.map(row).collect()
}

pub(super) fn walls(
    job: &Job,
    body: &BodyOf,
    asked: &Settings,
    watch: &mut Watch,
) -> Result<BodyWalls, AnalysisError> {
    // A body without a layup keeps its material beside one that has plies.
    if asked.chosen("walls") == "layup" && Plies::are_on(job, body.solid) {
        refuse_chosen(job, body, "whose walls come from its plies")?;
        let (mesh, plies) = Plies::on(job, body.solid, &sizes(job, body), asked, watch)?;
        return Ok(BodyWalls {
            mesh,
            wall: plies.wall(),
            density: 0.0,
            plies: Some(plies),
        });
    }
    let own = body.material.as_deref();
    let own = own.ok_or(AnalysisError::BadInput("the material"))?;
    let mut chosen = chosen(job, body)?;
    chosen.extend(bends::walls(job, body, asked, &chosen));
    let thin = Thin {
        cells: match asked.chosen("cells") {
            "triangles" => Cells::Triangles,
            _ => Cells::Quads,
        },
        ..Thin::default()
    };
    Ok(BodyWalls {
        mesh: mesh_walls(&body.solid.solid, &sizes(job, body), &thin, &chosen, watch)?,
        wall: Wall::Even {
            material: elastic(own),
        },
        density: own.density,
        plies: None,
    })
}
