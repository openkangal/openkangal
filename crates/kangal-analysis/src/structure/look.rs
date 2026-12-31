// SPDX-License-Identifier: AGPL-3.0-or-later
//! The joints of a structure looked at on its meshes before anything is solved:
//! what meets, gaps and overlaps, how each begins, what is held twice and which
//! bodies stand alone (docs/design/mesh-connections.md, "Before the run").

use super::check::refuse;
use super::joints::{add_joint, coupling_error, sides_of, Parts, Sides};
use super::statics::model_of_bodies;
use super::{JointKind, Structure};
use crate::{AnalysisError, Meshed};
use glam::DVec3;
use kangal_fe::coupling::{Model, ModelLook, Note, NoteKind, PairLook};
use kangal_field::Mesh;

/// Less than this part of an element is rounding.
const NOTHING: f64 = 1e-6;

/// How the faces of a joint stand before any load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointStart {
    /// They hold together and never part.
    Tied,
    Touching,
    /// Nothing touches yet.
    Apart,
    /// They are in each other and press at once.
    Pressed,
    /// They could not be met; [`JointLook::fault`] says why.
    Fault,
}

/// A flat piece of the face that follows: its corners with the gap at each.
pub type GapPiece = ([DVec3; 3], [Option<f64>; 3]);

/// Faces of one joint.
#[derive(Clone, Debug, PartialEq)]
pub struct JointLook {
    /// Its number in [`Structure::joints`].
    pub joint: usize,
    pub start: JointStart,
    /// mm², and its part of the first and of the second faces.
    pub area: f64,
    pub shares: [f64; 2],
    /// The mean side of the elements on either, mm.
    pub sizes: [f64; 2],
    /// Least, mean and largest gap a study begins with, mm; below zero they
    /// press. Of faces that are tied the largest only.
    pub gap: [f64; 3],
    /// The same as the meshes lie.
    pub drawn: [f64; 3],
    /// Nodes that touch at the start, and all that can.
    pub touching: usize,
    pub nodes: usize,
    pub pieces: Vec<GapPiece>,
    pub fault: Option<String>,
}

/// All joints between faces, and what is doubtful.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StructureLook {
    pub joints: Vec<JointLook>,
    /// Bodies no joint is on.
    pub alone: Vec<usize>,
    /// What supports and connections ask of the same nodes, in words.
    pub twice: Vec<String>,
}

/// Looks at `structure` on the meshes of [`super::mesh_structure`].
pub fn look_at_joints(
    structure: &Structure,
    meshed: &[&Meshed],
    stopped: &dyn Fn() -> bool,
) -> Result<StructureLook, AnalysisError> {
    if meshed.len() != structure.bodies.len() {
        return Err(refuse("not every body has its mesh".into()));
    }
    let mut meshes: Vec<Mesh> = meshed.iter().map(|m| (*m.mesh).clone()).collect();
    let sides = sides_of(structure, &mut meshes)?;
    let model = model_of_bodies(structure, meshes)?;
    let every: Vec<usize> = (0..structure.joints.len()).collect();
    let mut between = Vec::new();
    let (joints, notes) = match met(structure, &sides, model.clone(), &every, stopped) {
        Ok(found) => found,
        // One that cannot be met is told beside the others, so each by itself.
        Err(AnalysisError::Condition(all)) => {
            let (mut joints, mut notes) = (Vec::new(), Vec::new());
            for k in every {
                match met(structure, &sides, model.clone(), &[k], stopped) {
                    Ok(own) => {
                        joints.extend(own.0);
                        notes.extend(own.1);
                    }
                    Err(AnalysisError::Condition(why)) => joints.push(fault(k, &why)),
                    Err(e) => return Err(e),
                }
            }
            // The supports are in every one of them.
            let mut once: Vec<Note> = Vec::new();
            for note in notes {
                if !once.contains(&note) {
                    once.push(note);
                }
            }
            // Each can be met; what is wrong is between them.
            if joints.iter().all(|j| j.fault.is_none()) {
                between.push(all);
            }
            (joints, once)
        }
        Err(e) => return Err(e),
    };
    between.extend(notes.iter().filter_map(twice));
    let on = |b: usize| {
        let mut all = structure.joints.iter().flat_map(|j| j.kind.sides());
        all.any(|side| side.iter().any(|f| f.body == b))
    };
    Ok(StructureLook {
        joints,
        alone: match structure.bodies.len() {
            1 => Vec::new(),
            n => (0..n).filter(|b| !on(*b)).collect(),
        },
        twice: between,
    })
}

/// The joints `which` met in `model`, and what the equations noted.
fn met(
    structure: &Structure,
    sides: &[Sides],
    mut model: Model,
    which: &[usize],
    stopped: &dyn Fn() -> bool,
) -> Result<(Vec<JointLook>, Vec<Note>), AnalysisError> {
    let mut parts = Vec::with_capacity(which.len());
    for &k in which {
        let joint = &structure.joints[k];
        parts.push(add_joint(structure, joint, &sides[k], &mut model, false)?);
    }
    let found = (model.look(stopped)).map_err(|e| coupling_error("the connections", e))?;
    let faces = |k: usize| matches!(structure.joints[k].kind, JointKind::Faces { .. });
    let joints = which.iter().zip(&parts).filter(|(k, _)| faces(**k));
    let joints = joints.map(|(&k, own)| match own {
        Parts::Contacts(all) => of_contacts(k, all, &found),
        Parts::Ties(all) => of_ties(k, all, &found),
        _ => empty(k),
    });
    Ok((joints.collect(), found.notes.clone()))
}

fn of_ties(joint: usize, all: &[usize], found: &ModelLook) -> JointLook {
    let own = || all.iter().map(|i| &found.ties[*i]);
    let most = own().map(|t| t.gap).fold(0.0, kangal_field::larger);
    JointLook {
        start: JointStart::Tied,
        area: own().map(|t| t.area).sum(),
        shares: [
            own().map(|t| t.first_share).fold(0.0, kangal_field::larger),
            own()
                .map(|t| t.second_share)
                .fold(0.0, kangal_field::larger),
        ],
        gap: [0.0, 0.0, most],
        drawn: [0.0, 0.0, most],
        ..empty(joint)
    }
}

fn empty(joint: usize) -> JointLook {
    JointLook {
        joint,
        start: JointStart::Apart,
        area: 0.0,
        shares: [0.0; 2],
        sizes: [0.0; 2],
        gap: [0.0; 3],
        drawn: [0.0; 3],
        touching: 0,
        nodes: 0,
        pieces: Vec::new(),
        fault: None,
    }
}

fn fault(joint: usize, why: &str) -> JointLook {
    JointLook {
        start: JointStart::Fault,
        fault: Some(why.to_owned()),
        ..empty(joint)
    }
}

/// The pairs of smooth faces `all` that one joint became.
fn of_contacts(joint: usize, all: &[usize], found: &ModelLook) -> JointLook {
    let own = || all.iter().map(|i| &found.contacts[*i]);
    let area: f64 = own().map(|p| p.area).sum();
    let nothing = |p: &PairLook| NOTHING * p.sizes[0].min(p.sizes[1]);
    let range = |of: &dyn Fn(&PairLook) -> [f64; 3]| {
        let each: Vec<(f64, [f64; 3])> = own().map(|p| (p.area, of(p))).collect();
        [
            each.iter().map(|e| e.1[0]).fold(f64::INFINITY, f64::min),
            each.iter().map(|e| e.0 * e.1[1]).sum::<f64>() / area.max(f64::MIN_POSITIVE),
            each.iter()
                .map(|e| e.1[2])
                .fold(f64::NEG_INFINITY, f64::max),
        ]
    };
    let count = |of: &dyn Fn(&PairLook, f64) -> bool| -> usize {
        let each = own().map(|p| p.nodes.iter().filter(|n| of(p, n.gap)).count());
        each.sum()
    };
    let touching = count(&|p, gap| gap <= nothing(p));
    let pressed = count(&|p, gap| gap < -nothing(p));
    let pieces = own().flat_map(|p| {
        p.pieces.iter().map(|(corners, nodes)| {
            let gaps = nodes.map(|n| n.map(|n| p.nodes[n].gap));
            (corners.map(DVec3::from), gaps)
        })
    });
    let share = |i: usize| own().map(|p| p.shares[i]).fold(0.0, kangal_field::larger);
    let size = |i: usize| own().map(|p| p.sizes[i]).fold(0.0, kangal_field::larger);
    JointLook {
        joint,
        start: match (touching, pressed) {
            (0, _) => JointStart::Apart,
            (_, 0) => JointStart::Touching,
            _ => JointStart::Pressed,
        },
        area,
        shares: [share(0), share(1)],
        sizes: [size(0), size(1)],
        gap: range(&|p| p.range(|n| n.gap)),
        drawn: range(&|p| p.range(|n| n.drawn)),
        touching,
        nodes: own().map(|p| p.nodes.len()).sum(),
        pieces: pieces.collect(),
        fault: None,
    }
}

fn twice(note: &Note) -> Option<String> {
    let with = match note.with.as_slice() {
        [] => note.group.clone(),
        with => format!("{} and {}", note.group, with.join(", ")),
    };
    let (count, at) = (note.count, &note.example);
    match note.kind {
        NoteKind::Redundant => None,
        NoteKind::ConstrainedTwice => Some(format!(
            "{with}: both hold the same nodes, {count} times, first at {at}"
        )),
        NoteKind::Cycle => Some(format!(
            "{with}: their nodes follow each other in a ring, {count} times, first at {at}"
        )),
    }
}
