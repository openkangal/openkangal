// SPDX-License-Identifier: AGPL-3.0-or-later
//! The joints of a structure as connections of the element layer
//! (docs/design/analysis-bodies.md, docs/design/mesh-connections.md).

use super::check::refuse;
use super::faces::{distance, gaps, group, smooth_pieces, Group};
use super::fasteners::{add_connector, add_strut, add_weld, WeldParts};
use super::loose::by_body;
use super::{BodyFace, Bolt, FaceJoint, Joint, JointKind, Spring, StartGap, Structure};
use crate::compute::{condition_error, solve_error};
use crate::loads::centre;
use crate::supports::sides;
use crate::AnalysisError;
use glam::DVec3;
use kangal_fe::coupling::{
    Contact, ContactLaw, CouplingError, FaceRef, Link, LinkKind, Model, Point, PointSpring,
    Section, Start, Tie, TieKind, Zone,
};
use kangal_field::Mesh;
use kangal_geom::surface::Surface;

/// Faces that have less than this part in common do not count as touching.
const TOUCHING: f64 = 1e-4;
/// How far from its axis a bolt presses when nothing else is said, in
/// diameters: the usual head.
pub(crate) const USUAL_BEARING: f64 = 0.8;
/// The length of thread on either side of the end of a bolt that carries, in
/// diameters: the first turns take nearly all of it.
pub(crate) const CARRYING_THREAD: f64 = 1.0;

/// What became of a joint: numbers of parts of the model.
#[derive(Clone, Debug)]
pub(super) enum Parts {
    /// It holds as it is.
    Ties(Vec<usize>),
    /// It can part.
    Contacts(Vec<usize>),
    /// The bolt, the link to its first faces, and the area it presses on.
    Bolt {
        bolt: usize,
        link: usize,
        area: f64,
    },
    /// The link to its first faces.
    Spring {
        link: usize,
    },
    Weld(WeldParts),
    /// A joint between points of the element layer.
    Connector(usize),
    /// The faces are apart and nothing brings them together.
    Apart,
}

/// The faces of a joint as sets of the meshes, side by side.
pub(super) type Sides = [Vec<Group>; 2];

/// Puts the faces of every joint into `meshes`.
pub(super) fn sides_of(
    structure: &Structure,
    meshes: &mut [Mesh],
) -> Result<Vec<Sides>, AnalysisError> {
    let mut out = Vec::with_capacity(structure.joints.len());
    for (k, joint) in structure.joints.iter().enumerate() {
        let mut sides: Sides = Default::default();
        for (i, faces) in joint.kind.sides().into_iter().enumerate() {
            for (n, (body, faces)) in pieces(structure, meshes, joint, faces)?
                .into_iter()
                .enumerate()
            {
                let name = format!("joint:{k}:{i}:{n}");
                sides[i].push(group(&structure.bodies, meshes, body, faces, name)?);
            }
        }
        out.push(sides);
    }
    Ok(out)
}

/// The faces that go together: all of a body, but only smooth pieces when
/// the joint can slide.
fn pieces(
    structure: &Structure,
    meshes: &[Mesh],
    joint: &Joint,
    faces: &[BodyFace],
) -> Result<Vec<(usize, Vec<usize>)>, AnalysisError> {
    match &joint.kind {
        JointKind::Faces { behaviour, .. } if *behaviour != FaceJoint::Bonded => {
            smooth_pieces(&structure.bodies, meshes, faces)
        }
        _ => Ok(by_body(faces)),
    }
}

/// Adds every joint to `model`, which has the bodies already. `linear`
/// joins faces that can part as they stand without load.
pub(super) fn add_joints(
    structure: &Structure,
    sides: &[Sides],
    model: &mut Model,
    linear: bool,
) -> Result<Vec<Parts>, AnalysisError> {
    let all = structure.joints.iter().zip(sides);
    all.map(|(joint, sides)| add_joint(structure, joint, sides, model, linear))
        .collect()
}

/// Adds one joint, whose faces are `sides`.
pub(super) fn add_joint(
    structure: &Structure,
    joint: &Joint,
    sides: &Sides,
    model: &mut Model,
    linear: bool,
) -> Result<Parts, AnalysisError> {
    match &joint.kind {
        JointKind::Faces { .. } => add_faces(structure, joint, sides, model, linear),
        JointKind::Bolt(bolt) => add_bolt(structure, joint, bolt, sides, model),
        JointKind::Spring(spring) => add_spring(joint, spring, sides, model),
        JointKind::Weld(weld) => add_weld(structure, joint, weld, sides, model),
        JointKind::Connector(connector) => add_connector(joint, connector, sides, model),
        JointKind::Strut(strut) => add_strut(joint, strut, sides, model),
    }
}

fn add_faces(
    structure: &Structure,
    joint: &Joint,
    sides: &Sides,
    model: &mut Model,
    linear: bool,
) -> Result<Parts, AnalysisError> {
    let JointKind::Faces {
        behaviour,
        start,
        reach,
        ..
    } = &joint.kind
    else {
        return Ok(Parts::Apart);
    };
    let kind = match behaviour {
        FaceJoint::Bonded => TieKind::Bonded,
        FaceJoint::Sliding | FaceJoint::Touching => TieKind::Sliding,
        FaceJoint::Friction(f) if *f == 0.0 => TieKind::Sliding,
        FaceJoint::FrictionUpTo(f, _) if *f == 0.0 => TieKind::Sliding,
        FaceJoint::Friction(_)
        | FaceJoint::FrictionUpTo(..)
        | FaceJoint::Rough
        | FaceJoint::Glued(_) => TieKind::Bonded,
    };
    let opens = behaviour.opens();
    // Faces drawn or set apart do not touch without load.
    if linear && opens && matches!(start, StartGap::Set(g) if *g > 0.0) {
        return Ok(Parts::Apart);
    }
    let (mut ties, mut contacts) = (Vec::new(), Vec::new());
    for a in &sides[0] {
        for b in &sides[1] {
            let start = starting(structure, model, *start, a, b);
            let reach = reach.or_else(|| overlap_reach(structure, &start, a));
            if !touch(model, &joint.name, a, b, reach)? {
                continue;
            }
            let normals = [a.normals.clone(), b.normals.clone()];
            let faces = [a.at.clone(), b.at.clone()];
            if opens && !linear {
                contacts.push(model.contacts.len());
                model
                    .contacts
                    .push(contact(joint, *behaviour, faces, start, reach, normals));
            } else {
                let [first, second] = faces;
                let mut tie = Tie::new(joint.name.clone(), first, second, kind);
                tie.max_gap = reach;
                tie.normals = normals;
                ties.push(model.ties.len());
                model.ties.push(tie);
            }
        }
    }
    if !contacts.is_empty() {
        return Ok(Parts::Contacts(contacts));
    }
    if !ties.is_empty() {
        return Ok(Parts::Ties(ties));
    }
    if linear && opens && *start == StartGap::AsDrawn {
        return Ok(Parts::Apart);
    }
    Err(refuse(do_not_meet(joint, sides, model)))
}

fn do_not_meet(joint: &Joint, sides: &Sides, model: &Model) -> String {
    let of = |g: &'_ Group| &model.bodies[g.body].mesh;
    let pairs = sides[0]
        .iter()
        .flat_map(|a| sides[1].iter().map(move |b| (a, b)));
    let apart = pairs
        .map(|(a, b)| distance((of(a), a), (of(b), b)))
        .fold(f64::MAX, f64::min);
    format!(
        "{}: the faces do not meet. The least distance between their nodes is {apart:.3} mm; \
         move the bodies together, choose other faces or raise the distance up to which they \
         are joined",
        joint.name
    )
}

fn contact(
    joint: &Joint,
    behaviour: FaceJoint,
    [first, second]: [FaceRef; 2],
    start: Start,
    reach: Option<f64>,
    normals: [kangal_fe::coupling::NodeNormals; 2],
) -> Contact {
    let law = match behaviour {
        FaceJoint::Friction(f) | FaceJoint::FrictionUpTo(f, _) if f > 0.0 => {
            ContactLaw::Friction(f)
        }
        FaceJoint::Rough => ContactLaw::Rough,
        FaceJoint::Glued(glue) => ContactLaw::Glued(glue),
        _ => ContactLaw::Smooth,
    };
    let mut out = Contact::new(joint.name.clone(), first, second, law);
    out.start = start;
    out.max_gap = reach;
    out.normals = normals;
    if let FaceJoint::FrictionUpTo(_, most) = behaviour {
        out.most = Some(most);
    }
    out
}

fn starting(structure: &Structure, model: &Model, start: StartGap, a: &Group, b: &Group) -> Start {
    match start {
        StartGap::Closed => Start::Closed,
        StartGap::Set(gap) => Start::Set(gap),
        StartGap::AsDrawn => {
            let meshes = [a, b].map(|g| &model.bodies[g.body].mesh);
            let of =
                |from: &Group, to: &Group, mesh: &Mesh| gaps(&structure.bodies, mesh, from, to);
            Start::Nodes([of(a, b, meshes[0]), of(b, a, meshes[1])])
        }
    }
}

/// Faces that overlap more than the usual distance still belong together.
fn overlap_reach(structure: &Structure, start: &Start, a: &Group) -> Option<f64> {
    let Start::Nodes([gaps, _]) = start else {
        return None;
    };
    let usual = 0.1 * structure.bodies[a.body].mesh.size;
    // The far side of a round part overlaps by its whole size.
    let real = gaps.values().filter(|g| **g > -4.0 * usual);
    let deepest = real.fold(0.0f64, |m, g| m.max(-g));
    (2.0 * deepest > usual).then_some(2.0 * deepest)
}

fn touch(
    model: &Model,
    name: &str,
    a: &Group,
    b: &Group,
    reach: Option<f64>,
) -> Result<bool, AnalysisError> {
    let share = model.common_share(&a.at, &b.at, reach);
    Ok(share.map_err(|e| coupling_error(name, e))? > TOUCHING)
}

/// A point with a link that spreads its force over `at`, or what of it lies
/// in `zone`.
pub(super) fn linked(
    model: &mut Model,
    name: &str,
    place: DVec3,
    at: &Group,
    zone: Option<Zone>,
) -> (usize, usize) {
    let point = model.point(Point::new(name, place.into()));
    model.links.push(Link {
        name: name.to_string(),
        point,
        face: at.at.clone(),
        kind: LinkKind::Spreading,
        zone,
    });
    (point, model.links.len() - 1)
}

/// The part of the faces `at` that end `end` of a bolt holds on to.
pub(super) fn pressed(structure: &Structure, bolt: &Bolt, end: usize, at: &Group) -> Zone {
    let faces = &structure.bodies[at.body].solid.faces;
    let round = |f: &usize| matches!(faces[*f].surface, Surface::Cylinder(_));
    let (radius, reach) = if at.faces.iter().all(round) {
        (f64::INFINITY, CARRYING_THREAD * bolt.diameter)
    } else if bolt.bearing[end] > 0.0 {
        (bolt.bearing[end], f64::INFINITY)
    } else {
        (USUAL_BEARING * bolt.diameter, f64::INFINITY)
    };
    Zone {
        point: bolt.axis[end].into(),
        axis: (bolt.axis[1] - bolt.axis[0]).normalize().into(),
        radius,
        reach,
    }
}

fn add_bolt(
    structure: &Structure,
    joint: &Joint,
    bolt: &Bolt,
    sides: &Sides,
    model: &mut Model,
) -> Result<Parts, AnalysisError> {
    let (mut points, mut links, mut areas) = ([0; 2], [0; 2], [0.0; 2]);
    for (end, what) in ["head", "nut"].into_iter().enumerate() {
        let at = &sides[end][0];
        let zone = pressed(structure, bolt, end, at);
        let place = bolt.axis[end];
        (points[end], links[end]) = linked(model, &joint.name, place, at, Some(zone));
        let area = model.linked_area(&model.links[links[end]]);
        areas[end] = area.map_err(|e| coupling_error(&joint.name, e))?;
        if areas[end] <= 0.0 {
            let near = zone.radius.min(zone.reach);
            return Err(refuse(format!(
                "{}: nothing of the faces under its {what} lies within {near:.1} mm of its end",
                joint.name
            )));
        }
    }
    model.bolts.push(kangal_fe::coupling::Bolt {
        name: joint.name.clone(),
        ends: points,
        section: Section::round(bolt.diameter),
        material: kangal_fe::Material {
            e: bolt.material.young,
            nu: bolt.material.poisson,
        },
        preload: bolt.preload,
    });
    Ok(Parts::Bolt {
        bolt: model.bolts.len() - 1,
        link: links[0],
        area: areas[0],
    })
}

fn add_spring(
    joint: &Joint,
    spring: &Spring,
    sides: &Sides,
    model: &mut Model,
) -> Result<Parts, AnalysisError> {
    let mut middles = Vec::new();
    for at in sides.iter().flatten() {
        middles.push(middle(&model.bodies[at.body].mesh, &at.faces)?);
    }
    // Both ends at one place, so the spring makes no moment of its own.
    let place = middles.iter().sum::<DVec3>() / middles.len() as f64;
    let (from, link) = linked(model, &joint.name, place, &sides[0][0], None);
    let to = sides[1]
        .first()
        .map(|at| linked(model, &joint.name, place, at, None).0);
    let (along, about) = (spring.stiffness, spring.turning);
    model.springs.push(PointSpring {
        name: joint.name.clone(),
        from,
        to,
        stiffness: [along.x, along.y, along.z, about.x, about.y, about.z],
    });
    Ok(Parts::Spring { link })
}

/// The middle of `faces` of a mesh.
pub(super) fn middle(mesh: &Mesh, faces: &[usize]) -> Result<DVec3, AnalysisError> {
    let mut all = Vec::new();
    for &face in faces {
        all.extend_from_slice(sides(mesh, face).map_err(solve_error)?);
    }
    Ok(centre(mesh, &all).map_err(condition_error)?.1)
}

/// An error of the element layer in the words of the user.
pub(super) fn coupling_error(at: &str, e: CouplingError) -> AnalysisError {
    match e {
        CouplingError::Solve(e) => solve_error(kangal_fe::FeError::Solve(e)),
        CouplingError::Engine { body, error } => match solve_error(error) {
            AnalysisError::Solve(why) => AnalysisError::Solve(format!("{body}: {why}")),
            AnalysisError::TooLarge(why) => AnalysisError::TooLarge(format!("{body}: {why}")),
            other => other,
        },
        CouplingError::Loose(name) => refuse(format!("{name} is not held: it can move freely")),
        CouplingError::NoStiffness(name) => refuse(format!("{name} is not joined to anything")),
        CouplingError::NotSettled { contact, steps } => refuse(format!(
            "{contact}: which parts of the faces touch did not settle within {steps} steps. \
             Smaller elements on these faces, less friction or a smaller load can help"
        )),
        CouplingError::PreloadNotHeld(name) => refuse(format!(
            "{name}: nothing holds against its preload; the parts between head and nut must \
             touch or be joined"
        )),
        CouplingError::Unbalanced(off) => AnalysisError::Solve(format!(
            "the forces are not in balance (an error of {off:.1e} is left)"
        )),
        CouplingError::BadReference(what) => refuse(format!("{at}: {what} cannot be used")),
        e => refuse(e.to_string()),
    }
}
