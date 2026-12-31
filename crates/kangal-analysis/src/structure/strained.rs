// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stresses a displacement of all nodes makes, for studies that work with displacements
//! alone: responses by modes, a structure followed step by step.

use super::by_place::laws;
use super::Structure;
use crate::compute::{solve_error, unloaded};
use crate::{AnalysisError, Meshed, Watch};
use kangal_fe::directions::Placed;
use kangal_fe::Solution;
use kangal_field::Mesh;
use std::sync::Arc;

/// A body for the stresses of its motions.
#[derive(Clone, Debug)]
pub(super) struct Strained {
    pub mesh: Arc<Mesh>,
    pub material: crate::Material,
    /// Where its material follows the place, without the strain of its warmth.
    pub law: Option<Arc<Placed>>,
}

pub(super) fn strained_bodies(
    structure: &Structure,
    meshed: &[&Meshed],
) -> Result<Vec<Strained>, AnalysisError> {
    let all = meshed.iter().zip(&structure.bodies);
    let own = all.zip(laws(structure, meshed)?);
    Ok(own
        .map(|((m, b), law)| Strained {
            mesh: m.mesh.clone(),
            material: b.material,
            law: law.map(|law| Arc::new(law.unstrained())),
        })
        .collect())
}

/// The stress at all nodes for a displacement of all nodes, six numbers per node.
pub(super) fn stress_of(
    bodies: &[Strained],
    u: &[f64],
    watch: &Watch,
) -> Result<Vec<f64>, AnalysisError> {
    let mut out = Vec::with_capacity(2 * u.len());
    let mut rest = u;
    for Strained {
        mesh,
        material,
        law,
    } in bodies
    {
        let (own, others) = rest.split_at(3 * mesh.nodes.len());
        rest = others;
        let solution = Solution {
            displacement: own.to_vec(),
            reaction: Vec::new(),
        };
        let mut problem = unloaded(*material);
        problem.placed.clone_from(law);
        let found = kangal_fe::recover_with(mesh, &problem, &solution, &watch.stopped);
        out.extend(found.map_err(solve_error)?.nodal.iter().flatten());
    }
    Ok(out)
}
