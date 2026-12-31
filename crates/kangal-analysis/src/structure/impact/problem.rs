// SPDX-License-Identifier: AGPL-3.0-or-later
//! A structure as a study of `kangal-impact`.

use super::super::check::{check_loads, density, refuse};
use super::super::faces::Group;
use super::super::joints::sides_of;
use super::super::loads::body_loads;
use super::super::loose::by_body;
use super::super::masses::refuse_any;
use super::super::nonlinear::{law, nearest};
use super::super::statics::{hold, model_of_bodies};
use super::super::{FaceJoint, JointKind, Load, Structure};
use super::carried::{Fastener, Kind};
use super::{links, welds, Impact, JointBreak};
use crate::frequency::TONNE_PER_MM3;
use crate::supports::sides;
use crate::{Action, AnalysisError, Meshed};
use kangal_fe::coupling::Model;
use kangal_field::Mesh;
use kangal_impact::{Body, Bond, Hold, Layer, LinkBreak, NodeRef, Settings, Study};
use kangal_response::{Curve, Interpolation};

pub(super) struct Made {
    pub study: Study,
    /// The names of the joints behind the bonds.
    pub bonds: Vec<String>,
    /// The joints behind the links and layers of glue.
    pub fasteners: Vec<Fastener>,
    pub model: Model,
    pub notes: Vec<String>,
}

impl Made {
    /// Takes the points of the history as close as they are asked for; to be done
    /// when the end is known.
    pub fn sample(&mut self, impact: &Impact) {
        /// The engine takes no more.
        const MOST: f64 = 1e5;
        if let Some(every) = impact.every.filter(|e| *e > 0.0) {
            let own = &mut self.study.settings;
            // Points fall on steps, so not quite evenly.
            let count = (1.25 * own.end.most() / every).ceil().min(MOST) as usize;
            own.samples = own.samples.max(count);
        }
    }
}

/// How far faces may be apart to be joined when nothing is said, as a part
/// of the size of their mesh.
const REACH: f64 = 0.1;

pub(super) fn made(
    structure: &Structure,
    meshed: &[&Meshed],
    impact: &Impact,
) -> Result<Made, AnalysisError> {
    if meshed.len() != structure.bodies.len() || impact.bodies.len() != structure.bodies.len() {
        return Err(AnalysisError::BadInput(
            "not every body has its mesh and its motion",
        ));
    }
    refuse_any(structure, "an impact")?;
    super::super::by_place::refuse_any(structure, "a drop or an impact")?;
    let nodes: usize = meshed.iter().map(|m| m.nodes()).sum();
    if let Some(before) = &impact.before {
        let fits = before.tensions.len() == structure.joints.len();
        if before.displacement.len() != nodes || !fits {
            return Err(AnalysisError::BadInput(
                "the state it starts from belongs to other bodies or meshes",
            ));
        }
    }
    let mut meshes: Vec<Mesh> = meshed.iter().map(|m| (*m.mesh).clone()).collect();
    let groups = sides_of(structure, &mut meshes)?;
    let mut bodies = Vec::with_capacity(meshes.len());
    for ((body, mesh), moving) in structure.bodies.iter().zip(&meshes).zip(&impact.bodies) {
        bodies.push(Body {
            failure: moving.failure,
            velocity: moving.velocity.to_array(),
            spin: moving.spin,
            displacement: start_of(impact, &meshes, bodies.len()),
            ..Body::new(
                &body.name,
                mesh.clone(),
                law(body.material, &moving.behaviour),
                density(body, "its motion")? * TONNE_PER_MM3,
            )
        });
    }
    let mut study = Study::new(bodies, Settings::until(impact.end.most()));
    study.settings.end = impact.end;
    study.settings.samples = impact.samples;
    study.settings.frames = impact.frames;
    study.floors.clone_from(&impact.floors);
    study.friction = impact.friction;
    (study.sliding, study.itself) = (impact.sliding, impact.itself);
    study.settings.added = impact.added;
    study.rigid.clone_from(&impact.rigid);
    study.gravity = impact.gravity.to_array();
    if impact.watched.iter().any(|w| w.0 >= meshes.len()) {
        return Err(AnalysisError::BadInput("a point to follow"));
    }
    study.watched = (impact.watched.iter())
        .map(|&(body, at)| NodeRef {
            body,
            node: nearest(&meshes[body], at),
        })
        .collect();
    add_loads(structure, &meshes, impact, &mut study)?;
    let mut model = model_of_bodies(structure, meshes)?;
    add_holds(structure, &model, impact, &mut study)?;
    let (mut bonds, mut notes) = (Vec::new(), Vec::new());
    let mut fasteners = Vec::new();
    let tensions = impact
        .before
        .iter()
        .flat_map(|b| b.tensions.iter().copied());
    let tensions = tensions.chain(std::iter::repeat(None));
    let joints = structure.joints.iter().enumerate();
    for (((number, joint), own), pull) in joints.zip(&groups).zip(tensions) {
        let mut fasten = |kind| {
            fasteners.push(Fastener {
                joint: number,
                kind,
            })
        };
        let breaks = impact.breaks.iter().find(|b| b.0 == number).map(|b| b.1);
        if let JointKind::Weld(weld) = &joint.kind {
            let (parts, mut all) = welds::links(structure, joint, weld, own, &mut model)?;
            for (i, link) in all.iter_mut().enumerate() {
                let length = parts.pieces.get(i).map(|p| p.length);
                link.breaks = breaks.and_then(|b| limits(b, length));
            }
            let first = study.links.len();
            study.links.extend(all);
            let links = first..study.links.len();
            study.rows.push(links.clone());
            fasten(Kind::Weld { links, parts });
            continue;
        }
        if let Some(mut link) = links::link(structure, joint, own, &model, pull, &mut notes)? {
            if matches!(joint.kind, JointKind::Bolt(_)) {
                link.breaks = breaks.and_then(|b| limits(b, None));
            }
            fasten(Kind::Link(study.links.len()));
            study.links.push(link);
            continue;
        }
        let JointKind::Faces {
            behaviour, reach, ..
        } = &joint.kind
        else {
            continue;
        };
        let glue = match behaviour {
            FaceJoint::Bonded => None,
            FaceJoint::Sliding => {
                return Err(refuse(format!(
                    "{}: in an impact faces cannot slide without parting yet; let them touch",
                    joint.name
                )))
            }
            FaceJoint::Glued(glue) => Some(*glue),
            FaceJoint::FrictionUpTo(..) => {
                notes.push(format!(
                    "{}: in an impact its friction has no limit, and the one of the impact, {}, \
                     counts for all bodies",
                    joint.name, impact.friction
                ));
                continue;
            }
            // Bodies that meet touch anyway.
            FaceJoint::Friction(f) if (f - impact.friction).abs() > 1e-9 => {
                notes.push(format!(
                    "{}: the friction of the impact, {}, counts for all bodies",
                    joint.name, impact.friction
                ));
                continue;
            }
            _ => continue,
        };
        let layers = study.layers.len();
        for a in &own[0] {
            for b in &own[1] {
                let faces = |g: &Group| {
                    let sets = &model.bodies[g.body].mesh.side_sets;
                    sets.get(&g.at.set).cloned().unwrap_or_default()
                };
                let (first, second) = (faces(a), faces(b));
                let usual = REACH * size(&model.bodies[b.body].mesh, &second);
                let (first, second) = ((a.body, first), (b.body, second));
                let reach = reach.unwrap_or(usual);
                if let Some(glue) = glue {
                    study.layers.push(Layer {
                        first,
                        second,
                        reach,
                        glue,
                    });
                    continue;
                }
                // A rigid body leads what is bonded to it.
                let is_rigid = |b: &usize| impact.rigid.contains(b);
                let (first, second) = match (is_rigid(&first.0), is_rigid(&second.0)) {
                    (true, true) => {
                        return Err(refuse(format!(
                            "{}: both of its bodies are rigid, so they are one: leave one of \
                             them able to bend, or make them one body",
                            joint.name
                        )))
                    }
                    (true, false) => (second, first),
                    _ => (first, second),
                };
                // What is joined does not touch besides.
                study.apart.push([a.body, b.body]);
                bonds.push(joint.name.clone());
                study.bonds.push(Bond {
                    first,
                    second,
                    reach,
                });
            }
        }
        if glue.is_some() {
            fasten(Kind::Glue(layers..study.layers.len()));
        }
    }
    Ok(Made {
        study,
        bonds,
        fasteners,
        model,
        notes,
    })
}

/// The limits of one link; `length` is that of the piece of a seam.
fn limits(of: JointBreak, length: Option<f64>) -> Option<LinkBreak> {
    match (of, length) {
        (JointBreak::Each(limits), None) => Some(limits),
        (JointBreak::Seam { force, energy }, Some(length)) => Some(LinkBreak {
            pull: force * length,
            across: force * length,
            energy: energy * length,
            either_way: true,
            ..LinkBreak::NEVER
        }),
        _ => None,
    }
}

/// The displacements body `b` starts with; none without a state before.
fn start_of(impact: &Impact, meshes: &[Mesh], b: usize) -> Vec<f64> {
    let Some(before) = &impact.before else {
        return Vec::new();
    };
    let first: usize = meshes[..b].iter().map(|m| m.nodes.len()).sum();
    let own = &before.displacement[first..first + meshes[b].nodes.len()];
    own.iter().flat_map(|u| u.to_array()).collect()
}

/// The mean side of element faces.
fn size(mesh: &Mesh, faces: &[(u32, u8)]) -> f64 {
    let area = |&(e, f): &(u32, u8)| {
        let cut = mesh.corner_triangles(e as usize, f as usize).into_iter();
        let own = cut.map(|t| {
            let [a, b, c] = t.map(|n| glam::DVec3::from(mesh.nodes[n as usize]));
            0.5 * (b - a).cross(c - a).length()
        });
        own.sum::<f64>()
    };
    (2.3 * faces.iter().map(area).sum::<f64>() / faces.len().max(1) as f64).sqrt()
}

/// Holds what the restraints hold. Those that move their faces go the way of
/// their course.
fn add_holds(
    structure: &Structure,
    model: &Model,
    impact: &Impact,
    study: &mut Study,
) -> Result<(), AnalysisError> {
    if impact.moved.iter().any(Option::is_some) {
        return add_moved(structure, model, impact, study);
    }
    for (b, body) in model.bodies.iter().enumerate() {
        if !body.beds.is_empty() {
            return Err(refuse(format!(
                "{}: an impact does not know beds of springs yet",
                body.name
            )));
        }
        for (node, direction, value) in body.supports.all() {
            if value != 0.0 {
                return Err(refuse(format!(
                    "{}: a restraint that moves its faces does not say how fast; hold them at rest",
                    body.name
                )));
            }
            study.holds.push(Hold {
                body: b,
                node,
                direction,
                speed: None,
            });
        }
    }
    Ok(())
}

/// [`add_holds`] restraint by restraint.
fn add_moved(
    structure: &Structure,
    model: &Model,
    impact: &Impact,
    study: &mut Study,
) -> Result<(), AnalysisError> {
    let courses = impact.moved.iter().chain(std::iter::repeat(&None));
    for (restraint, course) in structure.restraints.iter().zip(courses) {
        for (b, own) in restraint.by_body() {
            let body = &model.bodies[b];
            let (mut supports, mut beds, mut rests) = Default::default();
            hold(
                structure,
                (b, own),
                &body.mesh,
                (&mut supports, &mut beds, &mut rests),
            )?;
            if !beds.is_empty() {
                return Err(refuse(format!(
                    "{}: an impact does not know beds of springs yet",
                    body.name
                )));
            }
            // By their length, those that go equally far together.
            let mut ways: Vec<(f64, usize)> = Vec::new();
            for (node, direction, value) in supports.all() {
                let speed = match (value != 0.0, course) {
                    (false, _) => None,
                    (true, None) => {
                        return Err(refuse(format!(
                            "{}: a restraint moves its faces and does not say when; give it a \
                             table over time, or hold them at rest",
                            body.name
                        )))
                    }
                    (true, Some(course)) => {
                        let known = ways.iter().find(|w| w.0 == value).map(|w| w.1);
                        Some(known.unwrap_or_else(|| {
                            let points = course.points().iter().map(|p| [p[0], value * p[1]]);
                            let own = Curve::new(points.collect(), Interpolation::Linear);
                            study.curves.push(own.unwrap_or(Curve::constant(0.0)));
                            let number = study.curves.len() - 1;
                            study.ways.push(number);
                            ways.push((value, number));
                            number
                        }))
                    }
                };
                study.holds.push(Hold {
                    body: b,
                    node,
                    direction,
                    speed,
                });
            }
        }
    }
    Ok(())
}

fn add_loads(
    structure: &Structure,
    meshes: &[Mesh],
    impact: &Impact,
    study: &mut Study,
) -> Result<(), AnalysisError> {
    for (load, course) in &impact.loads {
        if matches!(load, Load::Heat { .. } | Load::Warmed { .. }) {
            return Err(refuse("warming does not act in an impact".into()));
        }
        check_loads(structure, std::slice::from_ref(load))?;
        let curve = study.curves.len();
        study.curves.push(course.clone());
        if let Load::Room(room) = load {
            // One that is full all the time needs no curve, and may have a hole.
            let steady = course.points().iter().all(|p| p[1] == 1.0);
            let room = room.in_blow((!steady).then_some(curve), meshes)?;
            study.rooms.push(room);
            continue;
        }
        if let Load::Faces {
            action: Action::Pressure(pressure),
            faces,
        } = load
        {
            // It follows the faces as they move.
            for (body, faces) in by_body(faces) {
                let mut own = Vec::new();
                for face in faces {
                    let sides = sides(&meshes[body], face).map_err(crate::compute::solve_error)?;
                    own.extend_from_slice(sides);
                }
                study.loads.push(kangal_impact::Load::Pressure {
                    body,
                    faces: own,
                    value: *pressure,
                    curve,
                });
            }
            continue;
        }
        let all = body_loads(structure, meshes, std::slice::from_ref(load))?;
        for (body, own) in all.into_iter().enumerate() {
            study.loads.push(kangal_impact::Load::Forces {
                body,
                values: own.forces,
                curve,
            });
        }
    }
    Ok(())
}
