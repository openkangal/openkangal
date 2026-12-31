// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shell under the plies of a solid: elements on the faces they are laid
//! on, and the faces that lie over them.

use super::{LaidShell, OnCell};
use crate::compute::{check_mesh, joins_none, options, start};
use crate::laminate::heat;
use crate::thin::{unmeshed, Cells, ThinMesh, Wall};
use crate::{AnalysisError, MeshSpec, Stage, Watch};
use glam::DVec3;
use kangal_composite::{PlyMaterial, Surroundings};
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::solid_distance::{Feature, SolidDistance};

/// Meshes the faces `under` the plies of `solid`.
pub fn mesh_laid(
    solid: &Solid,
    under: &[FaceId],
    spec: &MeshSpec,
    watch: &mut Watch,
) -> Result<ThinMesh, AnalysisError> {
    check_mesh(solid, spec)?;
    joins_none(spec, "plies")?;
    start(watch, Stage::Mesh)?;
    let options = options(spec, watch.stopped);
    let found = kangal_midsurface::on_faces(solid, under, &options, Cells::Quads);
    found.map(ThinMesh::of).map_err(unmeshed)
}

/// The middle and the normal of each element.
pub fn middles(mesh: &ThinMesh) -> Vec<(DVec3, DVec3)> {
    let cells = mesh.cells().iter();
    cells
        .map(|cell| {
            let p: Vec<DVec3> = (cell.corners().iter())
                .map(|c| mesh.places()[*c as usize])
                .collect();
            let middle = p.iter().sum::<DVec3>() / p.len() as f64;
            // Of four corners the last one is not that of the first side.
            let across = (p[2] - p[0]).cross(p[p.len() - 1] - p[1]);
            let normal = match p.len() {
                3 => (p[1] - p[0]).cross(p[2] - p[0]),
                _ => across,
            };
            (middle, normal.normalize_or_zero())
        })
        .collect()
}

impl LaidShell {
    /// Lays the plies `on` each element of `mesh`, and finds the faces `over`
    /// them, so that what is held or loaded there reaches the shell. They may lie so
    /// far off as the plies are thick, or by `reach`, mm.
    pub fn lay(
        mesh: &mut ThinMesh,
        solid: &Solid,
        (over, reach): (&[FaceId], f64),
        on: Vec<OnCell>,
        materials: &[PlyMaterial],
        around: &Surroundings,
    ) -> Result<LaidShell, AnalysisError> {
        let middles = middles(mesh);
        if on.len() != middles.len() {
            return Err(AnalysisError::BadInput("the plies of the elements"));
        }
        let distance = SolidDistance::new(solid)
            .map_err(|e| AnalysisError::Condition(format!("the faces over the plies: {e}")))?;
        let mut wanted = vec![false; solid.faces.len()];
        over.iter()
            .filter(|f| **f < solid.faces.len())
            .for_each(|f| wanted[*f] = true);
        let cells: Vec<_> = (middles.iter().zip(on))
            .map(|((_, normal), on)| (*normal, on))
            .collect();
        let laid = LaidShell::new(&cells, materials, around)?;
        for (n, ((middle, _), (_, on))) in middles.iter().zip(&cells).enumerate() {
            let thick = laid.cells[n].laminate.thickness();
            // A thickness of play: the middle of an element lies beside a
            // curved face, and a step may pass over it.
            let top = *middle + on.up * thick;
            let near =
                distance.nearest_on_faces_within(top, &wanted, kangal_field::larger(thick, reach));
            let face = near.and_then(|n| match n.feature {
                Feature::Face(f) => Some(f),
                _ => None,
            });
            for t in mesh.middle.cells[n].triangles() {
                mesh.middle.bottoms[t] = face;
                mesh.middle.thickness[t] = thick;
                mesh.middle.drawn[t] = thick;
            }
        }
        Ok(laid)
    }

    /// The plies as the walls of a thin part.
    pub fn wall(&self) -> Wall {
        Wall::Laid {
            layers: self.cells.iter().map(|c| c.layers.clone()).collect(),
            of: (0u32..)
                .zip(&self.cells)
                .map(|(n, c)| (n, c.zero))
                .collect(),
            heat: self.cells.iter().map(|c| heat(&c.laminate)).collect(),
        }
    }
}
