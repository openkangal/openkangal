// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a nonlinear study gives. Design: `docs/design/nonlinear.md`,
//! "Results".

use super::point::PointFault;
use super::rooms::RoomState;
use super::{Paused, Quality, Righted};
use crate::coupling::{BoltForces, Bonding, PointJointForces, Standing, TieReport};
use kangal_field::Mesh;
use std::fmt;

/// A place in the history.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reached {
    /// The number of the stage.
    pub stage: usize,
    /// How far in it, 0 to 1.
    pub part: f64,
}

/// The largest value of something and where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Peak {
    pub value: f64,
    pub body: usize,
    /// In the undeformed part.
    pub at: [f64; 3],
}

/// How far plastic flow has come.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spread {
    /// The part of the volume that has yielded at any time.
    pub yielded: f64,
    /// The part that yields in this step.
    pub yielding: f64,
    /// The largest equivalent plastic strain at a point of an element.
    pub strain: Peak,
    /// The largest equivalent creep strain.
    pub creep: Peak,
}

/// One balanced step.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryPoint {
    pub at: Reached,
    /// The factor of each load set and of the motions of the supports.
    pub loads: Vec<f64>,
    pub moved: f64,
    /// The time since the start.
    pub hours: f64,
    pub iterations: usize,
    /// The tension of each bolt of the model.
    pub tensions: Vec<f64>,
    /// The displacement of each watched node.
    pub watched: Vec<[f64; 3]>,
    /// The sum of the loads on all bodies and points, on the deformed shape.
    pub applied: [f64; 3],
    /// The sum of the forces of the supports and beds of each body.
    pub held: Vec<[f64; 3]>,
    pub largest_displacement: Peak,
    pub spread: Spread,
    /// The energy the elastic strain keeps, and all the work plastic flow and
    /// creep have taken.
    pub elastic_energy: f64,
    pub plastic_work: f64,
    /// The work weak damping has taken: what a jump set free, and little
    /// beside.
    pub drag_work: f64,
    /// The closed rooms of the study.
    pub rooms: Vec<RoomState>,
    pub quality: Quality,
}

/// The fields of one body.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyState {
    /// Three values per node.
    pub displacement: Vec<f64>,
    /// The forces of the supports, three per node.
    pub reaction: Vec<f64>,
    /// The forces of the elastic beds, three per node.
    pub beds: Vec<f64>,
    /// The true (Cauchy) stress at each node, averaged over its elements.
    pub stress: Vec<[f64; 6]>,
    /// The equivalent plastic strain at each node, averaged likewise: all
    /// that was gathered, also when it went to and fro.
    pub plastic_strain: Vec<f64>,
    /// The equivalent creep strain likewise.
    pub creep_strain: Vec<f64>,
    /// For each element whether one of its points has yielded.
    pub yielded: Vec<bool>,
}

/// How two faces that can part stand.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactState {
    pub name: String,
    /// By node, numbered over all bodies as their meshes follow each other:
    /// the pressure on the face that has the nodes counted.
    pub pressure: Vec<(usize, f64)>,
    /// The force on the first face.
    pub force: [f64; 3],
    /// The area that touches.
    pub area: f64,
    /// The furthest the faces moved apart.
    pub gap: f64,
    pub standing: Standing,
    /// Of faces that are glued.
    pub bonding: Option<Bonding>,
    /// Of faces that wear.
    pub worn: Option<Worn>,
    /// Of a fluid that can enter.
    pub entered: Option<Entered>,
}

/// What faces have lost by rubbing up to here, the first and the second one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worn {
    /// The deepest place, mm.
    pub depth: [f64; 2],
    /// mm³.
    pub volume: [f64; 2],
    /// Off both faces together, by node of the face that has the nodes counted, mm.
    pub nodes: Vec<(usize, f64)>,
    /// The deepest place over the distance of two nodes. The mesh does not move with
    /// it, so it has to stay small.
    pub part: f64,
}

/// How far a fluid came into a joint.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Entered {
    /// mm².
    pub area: f64,
    /// With which it pushes the faces apart, N.
    pub force: f64,
    /// It fills the joint, or reached an edge round it from which it did not come, or
    /// another pressure.
    pub through: bool,
}

/// A step with its fields.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptStep {
    /// Its number in the history.
    pub history: usize,
    pub bodies: Vec<BodyState>,
    /// Displacement and rotation of each point of the model.
    pub points: Vec<[f64; 6]>,
    pub contacts: Vec<ContactState>,
    pub bolts: Vec<BoltForces>,
    /// What the welds, connectors and struts carry, in the order of the
    /// model.
    pub joints: Vec<PointJointForces>,
    /// How far the stress of the elements is from the smoothed one, as a
    /// part of it, over all bodies.
    pub stress_error: f64,
}

/// Why the load could not rise further.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cause {
    /// Plastic flow has cut through: the part moves without more load.
    Collapse,
    /// The balance is not stable: the part would buckle or snap over.
    Unstable,
    /// A point has more plastic strain than the hardening curve speaks of.
    BeyondCurve { strain: f64, last: f64 },
    /// Elements turned inside out; they are too distorted for this strain.
    Distorted { body: usize, at: [f64; 3] },
    /// The law of a body gave no answer there, however short the step.
    Law {
        body: usize,
        at: [f64; 3],
        fault: PointFault,
    },
    /// The forces did not come into balance; what was left, as a part of
    /// those at work, and in which body and where the most of it was.
    NoBalance {
        left: f64,
        most: Option<(usize, [f64; 3])>,
    },
    /// Only weak damping holds the body: it goes on moving under loads that
    /// stand.
    Adrift { body: usize },
    /// The way was not at its end after so many tries, in steps that stayed
    /// very short: the last state is in balance, but it does not settle to go on.
    Slow { tries: usize },
}

/// The last step in balance and what stands behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    pub cause: Cause,
    pub at: Reached,
    pub stage: String,
    pub spread: Spread,
    /// Where the last step moved most.
    pub moving: Peak,
}

/// How a study ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Ending {
    /// Every stage was carried through.
    Complete,
    /// The user ended it.
    Stopped,
    /// The load stops short.
    Limit(Limit),
}

/// Everything a study gives, as far as it came.
#[derive(Clone, Debug)]
pub struct Outcome {
    /// The meshes the results belong to (gaps of ties closed).
    pub meshes: Vec<Mesh>,
    /// Every balanced step; the first entry is the part without load.
    pub history: Vec<HistoryPoint>,
    /// The steps with fields, in order.
    pub kept: Vec<KeptStep>,
    pub ending: Ending,
    pub ties: Vec<TieReport>,
    /// The state at the end of the last stage that asked for it.
    pub paused: Option<Paused>,
    /// Every time the elements were put right ([`super::Study::puts_right`]).
    pub righted: Vec<Righted>,
}

impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let percent = |v: f64| 100.0 * v;
        let [x, y, z] = self.spread.strain.at;
        let near = format!("near ({x:.4}, {y:.4}, {z:.4})");
        match self.cause {
            Cause::Collapse => write!(
                f,
                "collapse at {:.1} % of \"{}\": plastic flow cuts through, {:.0} % of the volume has \
                 yielded, most {near}",
                percent(self.at.part),
                self.stage,
                percent(self.spread.yielded)
            ),
            Cause::Unstable => write!(
                f,
                "the balance becomes unstable at {:.1} % of \"{}\": the part buckles or snaps over",
                percent(self.at.part),
                self.stage
            ),
            Cause::BeyondCurve { strain, last } => write!(
                f,
                "beyond {:.1} % of \"{}\" the plastic strain {near} is {strain:.3}, but the hardening \
                 curve ends at {last:.3}",
                percent(self.at.part),
                self.stage
            ),
            Cause::Distorted { at: [x, y, z], .. } => write!(
                f,
                "beyond {:.1} % of \"{}\" elements near ({x:.4}, {y:.4}, {z:.4}) turn inside out",
                percent(self.at.part),
                self.stage
            ),
            Cause::Law {
                at: [x, y, z],
                fault,
                ..
            } => write!(
                f,
                "beyond {:.1} % of \"{}\", near ({x:.4}, {y:.4}, {z:.4}), {fault}",
                percent(self.at.part),
                self.stage
            ),
            Cause::NoBalance { left, most } => {
                write!(
                    f,
                    "no balance was found beyond {:.1} % of \"{}\" ({:.1e} of the forces is left",
                    percent(self.at.part),
                    self.stage,
                    left
                )?;
                match most {
                    Some((_, [x, y, z])) => {
                        write!(f, ", most of it near ({x:.4}, {y:.4}, {z:.4}))")
                    }
                    None => write!(f, ")"),
                }
            }
            Cause::Slow { tries } => write!(
                f,
                "\"{}\" was at {:.1} % after {tries} tries and goes on only in very short steps: the \
                 results are those of the last step in balance",
                self.stage,
                percent(self.at.part)
            ),
            Cause::Adrift { body } => write!(
                f,
                "body {} goes on moving at the end of \"{}\", and only the weak damping slows it: \
                 nothing holds it there",
                body + 1,
                self.stage
            ),
        }
    }
}
