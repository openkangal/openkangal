// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study puts on its mechanism beside the joints: forces on faces,
//! springs between parts and faces that may touch.

use super::bent::Bent;
use super::passed_on::{self, Picked};
use super::setting::{refuse, MM};
use super::table_force;
use crate::analysis::{Item, Load, BELT, CAM, CONTACT, SPRING, TABLE_FORCE, TEETH};
use crate::analysis_axes::in_part;
use crate::analysis_bodies::{face_among, taking, Taking};
use crate::analysis_mechanism::MechanismNow;
use crate::analysis_symbols::weighted_middle;
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_kernel::surface::Surface;
use kangal_motion::{Contact, Effort, Model, Push, Skin, Spring};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Which load of the study each push, spring, contact, pair of wheels, belt
/// and cam of the model is, and the radius of the roller of each cam.
#[derive(Default)]
pub(super) struct Acting {
    pub pushes: Vec<usize>,
    pub springs: Vec<usize>,
    pub contacts: Vec<usize>,
    pub teeth: Vec<usize>,
    pub belts: Vec<usize>,
    pub cams: Vec<usize>,
    pub rollers: Vec<f64>,
}

/// The faces of a load on one group of the mechanism: the solid of each by
/// its place in `on`, and the faces of it.
pub(super) type OnGroup = Vec<(usize, Vec<usize>)>;

/// The faces `load` stands on, by the groups of the mechanism.
pub(super) fn faces_of(
    job: &Job,
    now: &MechanismNow,
    on: &[Taking],
    load: &Item<Load>,
) -> Result<BTreeMap<usize, OnGroup>, AnalysisError> {
    let supports = job.a.with_groups(&load.supports, &load.groups);
    let mut out: BTreeMap<usize, OnGroup> = BTreeMap::new();
    for (body, face) in supports.iter().filter_map(|s| face_among(on, s)) {
        let group = now.members.get(&on[body].solid.feature).ok_or_else(|| {
            refuse(format!(
                "{} is on {}, which is no part of the mechanism",
                load.name, on[body].entry.name
            ))
        })?;
        let own = out.entry(*group).or_default();
        match own.iter_mut().find(|(b, _)| *b == body) {
            Some((_, faces)) => faces.push(face),
            None => own.push((body, vec![face])),
        }
    }
    Ok(out)
}

/// The parts `load` stands on, in the order their faces were picked.
fn picked(
    job: &Job,
    now: &MechanismNow,
    on: &[Taking],
    load: &Item<Load>,
) -> Result<Vec<Picked>, AnalysisError> {
    let faces = faces_of(job, now, on, load)?;
    let supports = job.a.with_groups(&load.supports, &load.groups);
    let mut order: Vec<usize> = Vec::new();
    for (body, _) in supports.iter().filter_map(|s| face_among(on, s)) {
        let group = now.members.get(&on[body].solid.feature);
        order.extend(group.filter(|g| !order.contains(g)));
    }
    let of = |body: usize| {
        let own = faces.get(&body)?;
        let all = own
            .iter()
            .flat_map(|(b, faces)| faces.iter().map(move |f| (*b, *f)));
        let radius =
            all.into_iter()
                .find_map(|(b, f)| match &on[b].solid.solid.faces.get(f)?.surface {
                    Surface::Cylinder(c) => Some(c.radius),
                    _ => None,
                });
        Some(Picked {
            body,
            middle: middle(on, own),
            radius: radius.unwrap_or(0.0),
        })
    };
    Ok(order.into_iter().filter_map(of).collect())
}

/// The middle of the faces, by their areas.
fn middle(on: &[Taking], faces: &OnGroup) -> DVec3 {
    let (mut sum, mut area) = (DVec3::ZERO, 0.0);
    for (body, own) in faces {
        let (s, a) = weighted_middle(on[*body].solid, own);
        sum += s;
        area += a;
    }
    sum / area
}

/// The areas of the faces with their directions, out of the solid.
fn outward(on: &[Taking], faces: &OnGroup) -> DVec3 {
    let mut out = DVec3::ZERO;
    for (body, own) in faces {
        let all = on[*body].solid.mesh.tris.iter();
        for t in all.filter(|t| own.contains(&(t.face as usize))) {
            let [a, b, c] = t.p;
            out += 0.5 * (b - a).cross(c - a);
        }
    }
    out
}

/// The triangles of the faces.
fn skin(on: &[Taking], faces: &OnGroup, tile: f64) -> Skin {
    let (mut points, mut triangles) = (Vec::new(), Vec::new());
    for (body, own) in faces {
        let all = on[*body].solid.mesh.tris.iter();
        for t in all.filter(|t| own.contains(&(t.face as usize))) {
            let first = points.len() as u32;
            points.extend(t.p);
            triangles.push([first, first + 1, first + 2]);
        }
    }
    Skin::new(&points, &triangles, tile)
}

/// The two groups a load between two parts stands on.
fn pair(
    load: &Item<Load>,
    faces: BTreeMap<usize, OnGroup>,
) -> Result<[(usize, OnGroup); 2], AnalysisError> {
    let all: Vec<_> = faces.into_iter().collect();
    <[_; 2]>::try_from(all).map_err(|all| {
        refuse(format!(
            "{} needs faces of exactly two parts that move on their own, it has those of {}",
            load.name,
            all.len()
        ))
    })
}

/// Adds the loads of the study to `model`.
pub(super) fn add(
    job: &Job,
    (now, solids, bent): (&MechanismNow, &[BodyOf], &Bent),
    model: &mut Model,
) -> Result<Acting, AnalysisError> {
    let on = taking(job.a, job.source);
    let mut out = Acting::default();
    for (i, load) in job.study.loads.iter().enumerate() {
        if let Load::Acceleration(pull) = load.what {
            model.gravity += DVec3::from(pull) * MM;
            continue;
        }
        let faces = faces_of(job, now, &on, load)?;
        let faces = match load.what {
            Load::Form(f) if [CONTACT.id, TEETH.id, BELT.id, CAM.id].contains(&f.of.id) => {
                bent.refuse_wandering(&load.name, &faces)?;
                faces
            }
            _ => bent.carrying(&load.name, faces)?,
        };
        match load.what {
            Load::DistributedForce(force) => {
                let own = Remote {
                    force: force.into(),
                    moment: DVec3::ZERO,
                    at: None,
                };
                push(load, &on, faces, own, model)?;
                out.pushes.push(i);
            }
            Load::Remote {
                force,
                moment,
                at,
                axes,
                follows,
            } => {
                let known = axes.directions().filter(|_| !follows);
                let own = known.ok_or_else(|| {
                    refuse(format!(
                        "{}: in a mechanism a force keeps its direction in space and takes those \
                         of the part or turned ones, not those of a face",
                        load.name
                    ))
                })?;
                let own = own.map(DVec3::from);
                let own = Remote {
                    force: in_part(own, force),
                    moment: in_part(own, moment) * MM,
                    at: at.map(DVec3::from),
                };
                push(load, &on, faces, own, model)?;
                out.pushes.push(i);
            }
            Load::Form(f) if f.of.id == SPRING.id => {
                let [a, b] = pair(load, faces)?;
                let points = [middle(&on, &a.1), middle(&on, &b.1)];
                let apart = points[0].distance(points[1]);
                let (stiffness, pull) = (f.settings.get("stiffness"), f.settings.get("pull"));
                let length = if stiffness > 0.0 {
                    apart - pull / stiffness
                } else {
                    apart
                };
                if length < 0.0 {
                    return Err(refuse(format!(
                        "{} pulls more than it can: without force it would be shorter than \
                         nothing",
                        load.name
                    )));
                }
                model.springs.push(Spring {
                    name: load.name.clone(),
                    bodies: [a.0, b.0],
                    points,
                    stiffness,
                    damping: f.settings.get("damping"),
                    length,
                });
                out.springs.push(i);
            }
            Load::Form(f) if f.of.id == TABLE_FORCE.id => {
                let mut parts = faces.into_iter();
                let one = parts.next().filter(|_| parts.next().is_none());
                let stands = one.map(|(body, own)| table_force::On {
                    body,
                    middle: middle(&on, &own),
                    area: outward(&on, &own),
                });
                if table_force::add(load, now, stands, model)? {
                    out.pushes.push(i);
                }
            }
            Load::Form(f) if f.of.id == CONTACT.id => {
                let [a, b] = pair(load, faces)?;
                let tile = f.settings.get("tile");
                let skins = [&a.1, &b.1].map(|own| Arc::new(skin(&on, own, tile)));
                model.contacts.push(Contact {
                    name: load.name.clone(),
                    bodies: [a.0, b.0],
                    skins,
                    stiffness: f.settings.get("stiffness"),
                    bounce: f.settings.get("bounce"),
                    friction: f.settings.get("friction"),
                });
                out.contacts.push(i);
            }
            Load::Form(f) if f.of.id == TEETH.id => {
                let own = picked(job, now, &on, load)?;
                passed_on::teeth(load, &f.settings, &own, (now, solids), model)?;
                out.teeth.push(i);
            }
            Load::Form(f) if f.of.id == BELT.id => {
                let own = picked(job, now, &on, load)?;
                passed_on::belt(load, &f.settings, &own, model)?;
                out.belts.push(i);
            }
            Load::Form(f) if f.of.id == CAM.id => {
                let own = picked(job, now, &on, load)?;
                passed_on::cam(load, &f.settings, &own, model)?;
                out.cams.push(i);
                out.rollers.push(own.get(1).map_or(0.0, |p| p.radius));
            }
            _ => {}
        }
    }
    bent.refuse_teeth(model)?;
    Ok(out)
}

/// A force and a moment from outside.
struct Remote {
    force: DVec3,
    moment: DVec3,
    /// `None`: at the middle of the faces.
    at: Option<DVec3>,
}

/// Adds a force that keeps its direction in space while its faces move.
fn push(
    load: &Item<Load>,
    on: &[Taking],
    faces: BTreeMap<usize, OnGroup>,
    of: Remote,
    model: &mut Model,
) -> Result<(), AnalysisError> {
    let mut all = faces.into_iter();
    let (Some((body, own)), None) = (all.next(), all.next()) else {
        let why = "needs faces of one part of the mechanism";
        return Err(refuse(format!("{} {why}", load.name)));
    };
    model.pushes.push(Push {
        name: load.name.clone(),
        body,
        at: of.at.unwrap_or_else(|| middle(on, &own)),
        force: of.force,
        moment: of.moment,
        turns: false,
        course: Effort::even(1.0),
        by: None,
    });
    Ok(())
}
