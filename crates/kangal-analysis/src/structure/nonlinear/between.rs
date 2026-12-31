// SPDX-License-Identifier: AGPL-3.0-or-later
//! What rubs off between faces that can part, and a pressure that enters there
//! (docs/design/nonlinear.md, "Wear" and "A fluid that enters a joint").

use super::super::check::refuse;
use super::super::joints::Parts;
use super::super::loose::by_body;
use super::super::{FaceJoint, JointKind, Load, Structure};
use super::Nonlinear;
use crate::supports::sides;
use crate::{Action, AnalysisError};
use kangal_fe::coupling::{FaceRef, Fluid, FluidSource, Model, Wear};
use kangal_field::Mesh;
use std::collections::BTreeSet;

/// Of a joint of faces that can part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Between {
    /// Its number in the structure.
    pub joint: usize,
    /// What the first and the second side lose by rubbing.
    pub wear: Option<Wear>,
    /// The pressure loads on the faces beside the joint enter where it is pressed with
    /// less than this times their pressure.
    pub enters: Option<f64>,
}

/// The pressures that can enter the joints: the number of each load with it.
fn pressures<'a>(
    loads: &'a [Load],
    joint: &'a JointKind,
) -> impl Iterator<Item = (usize, f64, Vec<(usize, Vec<usize>)>)> + 'a {
    let own = joint.sides();
    loads.iter().enumerate().filter_map(move |(set, load)| {
        let Load::Faces {
            action: Action::Pressure(pressure),
            faces,
        } = load
        else {
            return None;
        };
        let beside = |f: &&super::super::BodyFace| !own.iter().any(|s| s.contains(f));
        let faces: Vec<_> = faces.iter().filter(beside).copied().collect();
        (*pressure > 0.0 && !faces.is_empty()).then(|| (set, *pressure, by_body(&faces)))
    })
}

pub(super) fn check(
    structure: &Structure,
    loads: &[Load],
    how: &Nonlinear,
) -> Result<(), AnalysisError> {
    for own in &how.between {
        let joint = structure.joints.get(own.joint);
        let joint = joint.ok_or(AnalysisError::BadInput("the joint that wears"))?;
        let bad = |what: &str| Err(refuse(format!("{}: {what}", joint.name)));
        let JointKind::Faces { behaviour, .. } = &joint.kind else {
            return bad("only faces wear or let a pressure in");
        };
        if !behaviour.opens() || matches!(behaviour, FaceJoint::Glued(_)) {
            return bad("only faces that can part wear or let a pressure in, and glue does not");
        }
        if how.stages.iter().any(|s| s.follow.is_some()) {
            return bad(
                "wear and a pressure that enters need a given load; they are not followed beyond \
                 the largest one",
            );
        }
        if let Some(wear) = &own.wear {
            if !wear.is_usable() {
                return bad("the wear must be zero or more, and the repeats above zero");
            }
            if matches!(behaviour, FaceJoint::Rough) {
                return bad("faces that do not slide do not wear");
            }
        }
        if let Some(factor) = own.enters {
            if !(factor > 0.0 && factor.is_finite()) {
                return bad("the part of the pressure that keeps it out must be above zero");
            }
            if pressures(loads, &joint.kind).next().is_none() {
                return bad(
                    "a pressure is to enter, but no load is an even pressure on a face beside it",
                );
            }
        }
    }
    Ok(())
}

/// Puts it to the contacts of `model`.
pub(super) fn put(
    structure: &Structure,
    model: &mut Model,
    parts: &[Parts],
    loads: &[Load],
    how: &Nonlinear,
) -> Result<(), AnalysisError> {
    for own in &how.between {
        let Parts::Contacts(contacts) = &parts[own.joint] else {
            continue;
        };
        let joint = &structure.joints[own.joint];
        let mut begins = false;
        for contact in contacts {
            model.contacts[*contact].wear = own.wear;
            let Some(factor) = own.enters else { continue };
            let faces = {
                let c = &model.contacts[*contact];
                [c.first.clone(), c.second.clone()]
            };
            let mut sources = Vec::new();
            for (set, pressure, bodies) in pressures(loads, &joint.kind) {
                for (body, pressed) in bodies {
                    let mesh = &model.bodies[body].mesh;
                    let touching = touching(mesh, body, &faces);
                    let mut nodes = BTreeSet::new();
                    for face in pressed {
                        let own = sides(mesh, face).map_err(crate::compute::solve_error)?;
                        nodes.extend(nodes_of(mesh, own));
                    }
                    let nodes: BTreeSet<u32> = nodes.intersection(&touching).copied().collect();
                    if !nodes.is_empty() {
                        sources.push(FluidSource {
                            pressure,
                            set,
                            body,
                            nodes,
                        });
                    }
                }
            }
            if !sources.is_empty() {
                begins = true;
                model.contacts[*contact].fluid = Some(Fluid { factor, sources });
            }
        }
        if own.enters.is_some() && !begins {
            return Err(refuse(format!(
                "{}: a pressure is to enter, but none of the faces under pressure ends at an edge \
                 of the joint",
                joint.name
            )));
        }
    }
    Ok(())
}

fn nodes_of(mesh: &Mesh, sides: &[(u32, u8)]) -> BTreeSet<u32> {
    let of = |&(element, face): &(u32, u8)| mesh.face_nodes(element as usize, face.into());
    sides.iter().filter_map(of).flatten().collect()
}

/// The nodes of the joint on `body`.
fn touching(mesh: &Mesh, body: usize, faces: &[FaceRef; 2]) -> BTreeSet<u32> {
    let own = faces.iter().filter(|f| f.body == body);
    let sides = own.filter_map(|f| mesh.side_sets.get(&f.set));
    sides.flat_map(|s| nodes_of(mesh, s)).collect()
}
