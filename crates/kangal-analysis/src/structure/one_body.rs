// SPDX-License-Identifier: AGPL-3.0-or-later
//! A structure of one body without joints is a case of a single part and is
//! computed as such, so it gives the same numbers
//! (docs/design/analysis-bodies.md).

use super::check::check_loads;
use super::loads::of_body;
use super::{BodyFace, BodyRange, Load, Structure, StructureResult};
use super::{Fastened, Floating};
use crate::compute::compute_on;
use crate::{AnalysisError, Meshed, Restraint, StaticCase, Watch};

/// Is it a single part, held and without anything on it that such a case does
/// not know?
pub(super) fn is_one(structure: &Structure) -> bool {
    structure.bodies.len() == 1
        && structure.joints.is_empty()
        && structure.masses.is_empty()
        && structure.floating == Floating::Refused
}

/// The restraints of a single part.
pub(super) fn restraints(structure: &Structure) -> Vec<Restraint> {
    let of = |r: &super::Restraint| Restraint {
        hold: r.hold,
        faces: numbers(&r.faces),
        narrow: r.narrow.iter().map(|n| n.1).collect(),
    };
    structure.restraints.iter().map(of).collect()
}

fn numbers(faces: &[BodyFace]) -> Vec<usize> {
    faces.iter().map(|f| f.face).collect()
}

pub(super) fn compute_one(
    structure: &Structure,
    meshed: &Meshed,
    loads: &[Load],
    watch: &mut Watch,
) -> Result<StructureResult, AnalysisError> {
    check_loads(structure, loads)?;
    let body = &structure.bodies[0];
    let mut all = of_body(structure, 0, loads)?;
    all.extend(loads.iter().filter_map(|l| match l {
        Load::Faces { action, faces } => Some(crate::Load {
            action: *action,
            faces: numbers(faces),
        }),
        _ => None,
    }));
    let case = StaticCase {
        solid: body.solid,
        material: body.material,
        mesh: body.mesh.clone(),
        restraints: restraints(structure),
        loads: all,
    };
    let field = compute_on(meshed, &case, watch)?;
    Ok(StructureResult {
        bodies: vec![BodyRange {
            nodes: 0..field.nodes.len(),
            skin: 0..field.skin.len(),
        }],
        joints: Vec::new(),
        fastened: Fastened::default(),
        pressure: vec![0.0; field.nodes.len()],
        steps: 1,
        notes: Vec::new(),
        field,
    })
}
