// SPDX-License-Identifier: AGPL-3.0-or-later
//! A structure whose joints hold as they stand, as the studies about a loaded
//! state need it: buckling, vibration while turning, responses by modes
//! (docs/design/loaded-states.md).

use super::by_place::{laws, place};
use super::check::refuse;
use super::joints::{add_joints, coupling_error, sides_of};
use super::loose::{freedom, freedom_unheld, grounded};
use super::one_body::{is_one, restraints};
use super::statics::{add_skin, model_of_bodies, places};
use super::{
    masses, BodyRange, FaceJoint, Joint, JointKind, JointState, Motion, Structure, StructureResult,
};
use crate::compute::{solve_error, unloaded};
use crate::supports::{hold, need_conditions};
use crate::{AnalysisError, Hold, Meshed};
use glam::DVec3;
use kangal_fe::coupling::Model;
use kangal_fe::loaded::{LoadedError, Subject};
use kangal_fe::Problem;
use kangal_field::Mesh;

/// The problem of the element layer.
pub(super) enum Linear<'a> {
    One { mesh: &'a Mesh, problem: Problem },
    Joined(Box<Model>),
}

impl<'a> Linear<'a> {
    /// Of a structure without joints that can open; it must be held.
    pub fn new(structure: &Structure, meshed: &[&'a Meshed]) -> Result<Self, AnalysisError> {
        if meshed.len() != structure.bodies.len() {
            return Err(AnalysisError::BadInput("not every body has its mesh"));
        }
        refuse_loose(structure)?;
        let restraints = restraints(structure);
        if is_one(structure) && !need_conditions(&restraints) {
            let mesh: &Mesh = &meshed[0].mesh;
            let body = &structure.bodies[0];
            let mut problem = unloaded(body.material);
            problem.placed = laws(structure, meshed)?.swap_remove(0);
            hold(body.solid, &restraints, mesh, &mut problem).map_err(solve_error)?;
            return Ok(Linear::One { mesh, problem });
        }
        Ok(Linear::Joined(joined(structure, meshed)?))
    }

    /// Of a structure that is held or that nothing holds, in one form for
    /// both and for a single body too: for equations taken as a whole.
    pub fn whole(structure: &Structure, meshed: &[&Meshed]) -> Result<Box<Model>, AnalysisError> {
        if meshed.len() != structure.bodies.len() {
            return Err(AnalysisError::BadInput("not every body has its mesh"));
        }
        match grounded(structure) {
            true => refuse_loose(structure)?,
            false => refuse_apart(structure)?,
        }
        joined(structure, meshed)
    }

    /// Of a structure that nothing holds but that holds together, with its six
    /// motions as a whole: three values per node each.
    pub fn free(
        structure: &Structure,
        meshed: &[&'a Meshed],
    ) -> Result<(Self, Vec<Vec<f64>>), AnalysisError> {
        if meshed.len() != structure.bodies.len() {
            return Err(AnalysisError::BadInput("not every body has its mesh"));
        }
        refuse_apart(structure)?;
        let own = if is_one(structure) {
            let mut problem = unloaded(structure.bodies[0].material);
            problem.placed = laws(structure, meshed)?.swap_remove(0);
            Linear::One {
                mesh: &meshed[0].mesh,
                problem,
            }
        } else {
            Linear::Joined(joined(structure, meshed)?)
        };
        // The meshes of the subject: ties may have closed gaps.
        let nodes: Vec<DVec3> = match own.subject() {
            Subject::Joined(m) => m.bodies.iter().flat_map(|b| places(&b.mesh)).collect(),
            _ => places(&meshed[0].mesh),
        };
        Ok((own, as_a_whole(&nodes)))
    }

    pub fn subject(&self) -> Subject<'_> {
        match self {
            Linear::One { mesh, problem } => Subject::One { mesh, problem },
            Linear::Joined(model) => Subject::Joined(model),
        }
    }
}

/// The bodies with their joints, holds and masses.
fn joined(structure: &Structure, meshed: &[&Meshed]) -> Result<Box<Model>, AnalysisError> {
    let mut meshes: Vec<Mesh> = meshed.iter().map(|m| (*m.mesh).clone()).collect();
    let sides = sides_of(structure, &mut meshes)?;
    let mut model = model_of_bodies(structure, meshes)?;
    place(&mut model, &laws(structure, meshed)?);
    add_joints(structure, &sides, &mut model, true)?;
    masses::add_to(structure, &mut model)?;
    Ok(Box::new(model))
}

/// Refuses a structure that is not held, or not as a whole.
fn refuse_loose(structure: &Structure) -> Result<(), AnalysisError> {
    refuse_pressing(structure)?;
    if !grounded(structure) {
        return Err(AnalysisError::FreeToMove(6));
    }
    let free = freedom(structure)?.always.len();
    if free == 0 {
        return Ok(());
    }
    Err(refuse(format!(
        "the bodies can still move in {free} way(s) without any resistance; hold them or join them"
    )))
}

/// Refuses a structure that nothing holds and that does not hold together.
fn refuse_apart(structure: &Structure) -> Result<(), AnalysisError> {
    refuse_pressing(structure)?;
    let more = freedom_unheld(structure)?.always.len().saturating_sub(6);
    if more == 0 {
        return Ok(());
    }
    Err(refuse(format!(
        "the bodies can move against each other in {more} way(s) without any resistance; join them"
    )))
}

/// Refuses supports that only press in a study that takes the structure as it
/// stands: which part of them presses changes with the loads.
fn refuse_pressing(structure: &Structure) -> Result<(), AnalysisError> {
    let pressing = |r: &super::Restraint| matches!(r.hold, Hold::Resting { .. });
    if !structure.restraints.iter().any(pressing) {
        return Ok(());
    }
    Err(refuse(
        "a support that only presses counts in static and nonlinear studies alone: let it pull \
         too where its faces stay pressed"
            .into(),
    ))
}

/// The six motions of all `nodes` as one rigid body, about their middle.
fn as_a_whole(nodes: &[DVec3]) -> Vec<Vec<f64>> {
    let middle = nodes.iter().sum::<DVec3>() / nodes.len().max(1) as f64;
    let motion = |of: &dyn Fn(DVec3) -> DVec3| -> Vec<f64> {
        nodes
            .iter()
            .flat_map(|p| of(*p - middle).to_array())
            .collect()
    };
    let shifts = DVec3::AXES.map(|a| motion(&|_| a));
    let turns = DVec3::AXES.map(|a| motion(&|r| a.cross(r)));
    shifts.into_iter().chain(turns).collect()
}

/// `structure` with joints that hold as they stand in `state`: faces that
/// parted are left out, those that touch slide or stick.
pub(super) fn settled<'a>(
    structure: &Structure<'a>,
    state: Option<&StructureResult>,
    notes: &mut Vec<String>,
) -> Structure<'a> {
    let mut out = structure.clone();
    if let Some(state) = state {
        let mut results = state.joints.iter();
        out.joints
            .retain(|_| results.next().is_none_or(|r| r.state != JointState::Open));
    }
    for joint in &mut out.joints {
        let JointKind::Faces { behaviour, .. } = &mut joint.kind else {
            continue;
        };
        if behaviour.opens() {
            let slides = matches!(behaviour, FaceJoint::Touching | FaceJoint::Friction(0.0));
            let (kind, how) = if slides {
                (FaceJoint::Sliding, "but may slide")
            } else {
                (FaceJoint::Bonded, "and do not slide")
            };
            *behaviour = kind;
            notes.push(format!(
                "{}: the faces that touch stay together {how}",
                joint.name
            ));
        }
    }
    out
}

/// Does a joint need steps?
pub(super) fn can_open(structure: &Structure) -> bool {
    let opens =
        |k: &JointKind| matches!(k, JointKind::Faces { behaviour, .. } if behaviour.opens());
    structure.joints.iter().any(|j| opens(&j.kind))
}

/// Do restraints move their faces?
pub(super) fn moves(structure: &Structure) -> bool {
    let driven = |j: &Joint| match &j.kind {
        JointKind::Connector(c) => {
            (c.motions.iter()).any(|m| matches!(m, Motion::Driven(by) if *by != 0.0))
        }
        _ => false,
    };
    structure.restraints.iter().any(|r| r.hold.moves()) || structure.joints.iter().any(driven)
}

/// The same restraints and connectors, none of which moves its faces.
pub(super) fn without_motion<'a>(structure: &Structure<'a>) -> Structure<'a> {
    let mut out = structure.clone();
    for r in &mut out.restraints {
        if r.hold == Hold::Carried {
            r.hold = Hold::Clamp;
        }
        if let Hold::Directions { values, .. } = &mut r.hold {
            values.iter_mut().flatten().for_each(|v| *v = 0.0);
        }
    }
    for joint in &mut out.joints {
        let JointKind::Connector(c) = &mut joint.kind else {
            continue;
        };
        for motion in &mut c.motions {
            if let Motion::Driven(by) = motion {
                *by = 0.0;
            }
        }
    }
    out
}

/// The nodes and the skin of all bodies, one after the other.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    /// On the parts as designed.
    pub nodes: Vec<DVec3>,
    pub skin: Vec<[u32; 3]>,
    pub elements: usize,
    pub bodies: Vec<BodyRange>,
}

impl Shape {
    pub(super) fn of(meshed: &[&Meshed]) -> Shape {
        let mut out = Shape::default();
        for m in meshed {
            let first = out.nodes.len();
            let skin = add_skin(&mut out.skin, &m.mesh, first);
            out.nodes.extend(places(&m.mesh));
            out.elements += m.elements();
            out.bodies.push(BodyRange {
                nodes: first..out.nodes.len(),
                skin,
            });
        }
        out
    }
}

pub(super) fn options<'a>(stopped: &'a fn() -> bool) -> kangal_fe::SolveOptions<'a> {
    kangal_fe::SolveOptions {
        memory: kangal_limits::memory(),
        ..crate::compute::solve_options(stopped)
    }
}

/// The error in words; `unstable` says what a state that is not stable means
/// here.
pub(crate) fn loaded_error(e: LoadedError, unstable: &str) -> AnalysisError {
    match e {
        LoadedError::BadInput(what) => refuse(format!("{what}: this cannot be computed")),
        LoadedError::NotHeld => {
            refuse("a part or a piece of it is not held, or an element is degenerate".into())
        }
        LoadedError::Unstable => refuse(unstable.into()),
        LoadedError::CutsApart(part) => refuse(format!(
            "the two cut faces of the sector do not stay together, they move apart by {:.0} % of \
             the largest displacement: make the elements at the cuts smaller, or compute the \
             whole wheel",
            100.0 * part
        )),
        LoadedError::Fe(e) => solve_error(e),
        LoadedError::Joints(e) => coupling_error("the joints", e),
    }
}
