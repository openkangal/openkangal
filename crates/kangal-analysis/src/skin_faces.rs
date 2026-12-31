// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is known of the triangles of the skin besides their nodes: the face
//! of the solid each lies on, and the stress of its own element; and what
//! turns with a mode (docs/design/analysis-results-kept.md).

use crate::compute::solve_error;
use crate::own_stress::{own_stresses, FreeStrain};
use crate::supports::face_of_set;
use crate::{AnalysisError, Material, Meshed, Mode};
use glam::DVec3;
use std::collections::BTreeMap;

/// The stresses at the corners of a triangle: xx, yy, zz, yz, xz, xy, MPa.
pub type CornerStress = [[f64; 6]; 3];

impl Meshed {
    /// The face of the solid each triangle of the skin lies on, in the order
    /// of [`crate::StaticResult::skin`]; `u32::MAX` where there is none.
    pub fn skin_faces(&self) -> Vec<u32> {
        let mut of: BTreeMap<(u32, u8), u32> = BTreeMap::new();
        for (name, sides) in &self.mesh.side_sets {
            if let Some(face) = face_of_set(name) {
                of.extend(sides.iter().map(|s| (*s, face as u32)));
            }
        }
        let mut out = Vec::new();
        for (element, side) in self.mesh.outer_faces() {
            let face = of.get(&(element, side));
            let ty = self.mesh.element_type(element as usize);
            let count = ty.face_triangles(side as usize).len();
            out.extend(std::iter::repeat_n(
                face.copied().unwrap_or(u32::MAX),
                count,
            ));
        }
        out
    }

    /// The stress at each corner of each triangle of the skin, of its own
    /// element alone: not averaged with that of the elements beside it.
    /// `free`: the strain the material takes without stress.
    pub fn skin_stress(
        &self,
        displacement: &[DVec3],
        material: Material,
        free: FreeStrain,
    ) -> Result<Vec<CornerStress>, AnalysisError> {
        let mesh = &*self.mesh;
        if displacement.len() != mesh.nodes.len() {
            return Err(AnalysisError::BadInput("the displacements"));
        }
        let flat: Vec<f64> = displacement.iter().flat_map(DVec3::to_array).collect();
        let all = own_stresses(mesh, &flat, material, free)?;
        let mut out = Vec::new();
        for (element, side) in mesh.outer_faces() {
            let element = element as usize;
            let at = |i: usize| all.stress[all.first[element] + i];
            let own = mesh.element_type(element).face_triangles(side as usize);
            out.extend(own.into_iter().map(|t| t.map(at)));
        }
        Ok(out)
    }
}

/// For each mode the part of the moment of inertia about X, Y and Z through
/// the centre of mass that turns with it, 0 to 1. `densities`: one per body.
pub fn turning_shares(
    meshed: &Meshed,
    densities: &[f64],
    modes: &[Mode],
) -> Result<Vec<[f64; 3]>, AnalysisError> {
    let flat = |m: &Mode| -> Vec<[f64; 3]> { m.shape.iter().map(DVec3::to_array).collect() };
    let shapes: Vec<Vec<[f64; 3]>> = modes.iter().map(flat).collect();
    let shapes: Vec<&[[f64; 3]]> = shapes.iter().map(Vec::as_slice).collect();
    kangal_fe::turning_shares(&meshed.mesh, densities, &shapes).map_err(solve_error)
}
