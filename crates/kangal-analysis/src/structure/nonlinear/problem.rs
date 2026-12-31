// SPDX-License-Identifier: AGPL-3.0-or-later
//! The nonlinear case as a study of the element layer: one set of forces for
//! each load, so that every one has its own factor
//! (docs/design/nonlinear.md).

use super::super::check::heated;
use super::super::check::refuse;
use super::super::joints::{add_joints, sides_of, Parts};
use super::super::loads::body_loads;
use super::super::loose::{by_body, freedom};
use super::super::statics::model_of_bodies;
use super::super::{BodyFace, Load, Structure};
use super::own_state::uneven;
use super::present::there;
use super::{between, Behaviour, Nonlinear, Stage};
use crate::compute::condition_error;
use crate::supports::sides;
use crate::{Action, AnalysisError, Meshed};
use glam::DVec3;
use kangal_fe::conditions::LoadVector;
use kangal_fe::coupling::{Contact, ContactLaw, FaceRef, Model};
use kangal_fe::nonlinear::point::{BuiltIn, OwnLaw};
use kangal_fe::nonlinear::{Law, LoadSet, NodeRef, Room, Study, There, TurningForce, Uneven};
use kangal_field::Mesh;
use std::ops::Range;

pub(super) struct Problem {
    pub model: Model,
    /// What became of each joint of the structure.
    pub parts: Vec<Parts>,
    pub laws: Vec<Law>,
    sets: Vec<LoadSet>,
    stages: Vec<Stage>,
    watched: Vec<NodeRef>,
    there: Vec<There>,
    pub rooms: Vec<Room>,
    uneven: Vec<Uneven>,
    /// The contacts of bodies with themselves.
    pub own: Range<usize>,
}

/// Whether something must hold the bodies.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Begins {
    /// Static: weak springs keep those that only joints which can part hold.
    Held,
    /// In a motion the mass does, and a weak spring would be a false force.
    Moving,
}

impl Problem {
    pub fn new(
        structure: &Structure,
        meshed: &[&Meshed],
        loads: &[Load],
        how: &Nonlinear,
        begins: Begins,
    ) -> Result<Problem, AnalysisError> {
        let mut meshes: Vec<Mesh> = meshed.iter().map(|m| (*m.mesh).clone()).collect();
        let nodes = meshes.iter_mut().flat_map(|m| &mut m.nodes);
        for (node, by) in nodes.zip(&how.start_shape) {
            *node = (DVec3::from(*node) + *by).into();
        }
        let sets = loads
            .iter()
            .map(|l| set_of(structure, &meshes, l, how.large))
            .collect::<Result<Vec<_>, _>>()?;
        let mut rooms = Vec::new();
        for (set, load) in loads.iter().enumerate() {
            if let Load::Room(room) = load {
                rooms.push(room.at_rest(set, &meshes)?);
            }
        }
        let watched = (how.watched.iter())
            .map(|&(body, at)| NodeRef {
                body,
                node: nearest(&meshes[body], at),
            })
            .collect();
        let floating = if begins == Begins::Held && structure.bodies.len() > 1 {
            freedom(structure)?.floating
        } else {
            vec![false; structure.bodies.len()]
        };
        let sides = sides_of(structure, &mut meshes)?;
        let mut model = model_of_bodies(structure, meshes)?;
        for (body, floats) in model.bodies.iter_mut().zip(floating) {
            body.floats = floats;
        }
        let parts = add_joints(structure, &sides, &mut model, false)?;
        between::put(structure, &mut model, &parts, loads, how)?;
        let joined = model.contacts.len();
        if let Some(friction) = how.itself {
            add_own(structure, &mut model, friction)?;
        }
        let own = joined..model.contacts.len();
        let there = (how.present.iter())
            .map(|p| there(structure, &model, &parts, p))
            .collect::<Result<_, _>>()?;
        let laws = (structure.bodies.iter().zip(&how.behaviours))
            .map(|(body, behaviour)| law(body.material, behaviour))
            .collect();
        let stages = if how.stages.is_empty() {
            vec![Stage::all("Loading", loads.len(), 1.0)]
        } else {
            how.stages.clone()
        };
        Ok(Problem {
            model,
            parts,
            laws,
            sets,
            stages,
            watched,
            there,
            rooms,
            uneven: uneven(structure, meshed, how)?,
            own,
        })
    }

    pub fn study(&self, how: &Nonlinear) -> Study<'_> {
        Study {
            model: &self.model,
            laws: self.laws.clone(),
            large: how.large,
            loads: self.sets.clone(),
            stages: self.stages.clone(),
            control: how.control,
            keep: how.keep,
            watched: self.watched.clone(),
            drag: how.drag,
            there: self.there.clone(),
            eased: how.eased,
            puts_right: how.puts_right,
            rooms: self.rooms.clone(),
            uneven: self.uneven.clone(),
        }
    }
}

/// Lets each body touch itself anywhere on its skin.
fn add_own(structure: &Structure, model: &mut Model, friction: f64) -> Result<(), AnalysisError> {
    let law = match friction > 0.0 {
        true => ContactLaw::Friction(friction),
        false => ContactLaw::Smooth,
    };
    for (b, body) in structure.bodies.iter().enumerate() {
        let name = format!("own:{b}");
        let mesh = &mut model.bodies[b].mesh;
        let mut skin = Vec::new();
        for face in 0..body.solid.faces.len() {
            skin.extend_from_slice(sides(mesh, face).map_err(crate::compute::solve_error)?);
        }
        mesh.side_sets.insert(name.clone(), skin);
        let own = format!("{} with itself", body.name);
        let face = FaceRef::new(b, name);
        model.contacts.push(Contact::itself(own, face, law));
    }
    Ok(())
}

/// `behaviour` as a law that others can be put around; `None` for rubber and
/// for what relaxes.
pub fn own_law(material: crate::Material, behaviour: &Behaviour) -> Option<OwnLaw> {
    match law(material, behaviour) {
        Law::Own(own) => Some(own),
        other => BuiltIn::new(other).map(OwnLaw::new),
    }
}

pub(in super::super) fn law(material: crate::Material, behaviour: &Behaviour) -> Law {
    let crate::Material { young, poisson } = material;
    match behaviour {
        Behaviour::Elastic => Law::Elastic { young, poisson },
        Behaviour::Plastic(hardening) => Law::Plastic {
            young,
            poisson,
            hardening: hardening.clone(),
        },
        Behaviour::Creeping { creep, hardening } => Law::Creeping {
            young,
            poisson,
            hardening: hardening.clone(),
            creep: *creep,
        },
        Behaviour::Rubber { energy, bulk } => Law::Rubber {
            energy: energy.clone(),
            bulk: *bulk,
        },
        Behaviour::Relaxing {
            at_once,
            relaxation,
        } => Law::Relaxing {
            at_once: Box::new(law(material, at_once)),
            relaxation: relaxation.clone(),
        },
        Behaviour::Own(law) => Law::Own(law.clone()),
    }
}

/// One load as forces on the nodes, or as what it is where the way it acts
/// changes with the shape.
fn set_of(
    structure: &Structure,
    meshes: &[Mesh],
    load: &Load,
    large: bool,
) -> Result<LoadSet, AnalysisError> {
    let mut out = LoadSet {
        bodies: vec![Vec::new(); meshes.len()],
        ..LoadSet::default()
    };
    match load {
        Load::Heat { rise, bodies } => {
            out.free_strain = vec![0.0; meshes.len()];
            for b in heated(structure, bodies) {
                out.free_strain[b] = rise * structure.bodies[b].expansion.unwrap_or(0.0);
            }
        }
        // Not as forces: the stress would count the strain it wants to take.
        Load::Warmed { strain } => {
            for ((own, mesh), body) in strain.iter().zip(meshes).zip(&structure.bodies) {
                if own.len() != mesh.nodes.len() {
                    return Err(refuse(format!(
                        "{}: its temperatures belong to another mesh",
                        body.name
                    )));
                }
            }
            out.warmed.clone_from(strain);
        }
        Load::Faces {
            action: Action::Pressure(pressure),
            faces,
        } if large => {
            for (b, faces) in by_body(faces) {
                for face in faces {
                    let sides = sides(&meshes[b], face).map_err(crate::compute::solve_error)?;
                    out.bodies[b].extend(sides.iter().map(|&(element, face)| {
                        kangal_fe::Load::Pressure {
                            element: element as usize,
                            face: face as usize,
                            pressure: *pressure,
                        }
                    }));
                }
            }
        }
        // One of the rooms of the study, which this load fills.
        Load::Room(_) => {}
        Load::Faces {
            action:
                Action::Remote {
                    force,
                    moment,
                    at,
                    follows: true,
                },
            faces,
        } if large => {
            out.turning = vec![turning(structure, meshes, (*force, *moment, *at), faces)?];
        }
        Load::Pressed(_) | Load::Spread(_) if large => {
            let on_sides = match load {
                Load::Spread(spread) => spread.on_sides(meshes)?,
                Load::Pressed(pressed) => pressed.on_sides(meshes)?,
                _ => Vec::new(),
            };
            for (to, sides) in out.bodies.iter_mut().zip(on_sides) {
                to.extend(sides.into_iter().map(|((element, face), pressure)| {
                    kangal_fe::Load::Pressure {
                        element: element as usize,
                        face: face as usize,
                        pressure,
                    }
                }));
            }
        }
        load => {
            let all = body_loads(structure, meshes, std::slice::from_ref(load))?;
            for ((to, own), mesh) in out.bodies.iter_mut().zip(all).zip(meshes) {
                let forces = LoadVector::of(mesh, own.forces).map_err(condition_error)?;
                *to = forces.to_loads();
            }
        }
    }
    Ok(out)
}

/// A force and a moment at a place that turn along with `faces`.
fn turning(
    structure: &Structure,
    meshes: &[Mesh],
    (force, moment, at): (DVec3, DVec3, Option<DVec3>),
    faces: &[BodyFace],
) -> Result<TurningForce, AnalysisError> {
    let [(body, _)] = by_body(faces)[..] else {
        return Err(refuse(
            "a force that turns along stands on faces of several bodies, which turn each in its \
             own way: give each body its own load"
                .into(),
        ));
    };
    // The part of an even traction that each node takes.
    let even = Load::Faces {
        action: Action::Force(DVec3::X),
        faces: faces.to_vec(),
    };
    let all = body_loads(structure, meshes, &[even])?;
    let shares: Vec<(u32, f64)> = (0u32..)
        .zip(all[body].forces.chunks_exact(3).map(|f| f[0]))
        .filter(|s| s.1.abs() > 1e-12)
        .collect();
    let place = |n: u32| DVec3::from(meshes[body].nodes[n as usize]);
    let middle = || shares.iter().map(|s| place(s.0) * s.1).sum::<DVec3>();
    Ok(TurningForce {
        body,
        force: force.into(),
        moment: moment.into(),
        at: at.unwrap_or_else(middle).into(),
        shares,
    })
}

pub(in super::super) fn nearest(mesh: &Mesh, at: DVec3) -> u32 {
    let away = |p: &[f64; 3]| DVec3::from(*p).distance_squared(at);
    let nodes = (0u32..).zip(&mesh.nodes);
    nodes
        .min_by(|a, b| away(a.1).total_cmp(&away(b.1)))
        .map_or(0, |n| n.0)
}
