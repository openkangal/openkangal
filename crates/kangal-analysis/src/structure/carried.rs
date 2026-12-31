// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces that move as another study says (docs/design/details.md): the
//! displacements come as a load, because they stand at the nodes of the mesh
//! and change with it.

use super::check::refuse;
use super::statics::model_of_bodies;
use super::{Load, Structure};
use crate::compute::{condition_error, solve_error};
use crate::supports::nodes;
use crate::{AnalysisError, Hold};
use glam::DVec3;
use kangal_fe::coupling::Model;
use kangal_field::Mesh;

/// The bodies with their supports, those of `Hold::Carried` moved as `loads`
/// say.
pub(super) fn model(
    structure: &Structure,
    meshes: Vec<Mesh>,
    loads: &[Load],
) -> Result<Model, AnalysisError> {
    let is_carried = |r: &&super::Restraint| r.hold == Hold::Carried;
    if !structure.restraints.iter().any(|r| is_carried(&r)) {
        return model_of_bodies(structure, meshes);
    }
    let mut others = structure.clone();
    others.restraints.retain(|r| r.hold != Hold::Carried);
    let mut model = model_of_bodies(&others, meshes)?;
    let given = loads.iter().find_map(|l| match l {
        Load::Carried { moves } => Some(moves),
        _ => None,
    });
    let given = given.ok_or_else(|| {
        refuse("faces are to move as in another study, and none goes into this one".into())
    })?;
    for r in structure.restraints.iter().filter(is_carried) {
        for (b, own) in r.by_body() {
            let to = &mut model.bodies[b];
            for &face in &own.faces {
                for &n in nodes(&to.mesh, face).map_err(solve_error)? {
                    let found = given[b].binary_search_by_key(&n, |m| m.0);
                    let by = found.map(|i| given[b][i].1).map_err(|_| {
                        refuse(format!(
                            "{}: the motions of its faces belong to another mesh",
                            structure.bodies[b].name
                        ))
                    })?;
                    for (axis, by) in DVec3::AXES.into_iter().zip(by.to_array()) {
                        to.supports
                            .hold(n, axis.into(), by)
                            .map_err(condition_error)?;
                    }
                }
            }
        }
    }
    Ok(model)
}
