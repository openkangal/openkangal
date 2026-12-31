// SPDX-License-Identifier: AGPL-3.0-or-later
//! How two bodies of a structure hold on to each other
//! (docs/design/analysis-bodies.md).

use super::fastener::{Connector, Strut, Weld};
use super::BodyFace;
use crate::Material;
use glam::DVec3;
pub use kangal_fe::coupling::Glue;

/// A named joint; results and messages are given by its place in the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    pub name: String,
    pub kind: JointKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum JointKind {
    /// Two groups of faces that lie on each other.
    Faces {
        first: Vec<BodyFace>,
        second: Vec<BodyFace>,
        behaviour: FaceJoint,
        start: StartGap,
        /// Parts of the faces further apart than this are not joined, mm;
        /// `None`: in proportion to the elements.
        reach: Option<f64>,
    },
    Bolt(Bolt),
    Spring(Spring),
    Weld(Weld),
    Connector(Connector),
    Strut(Strut),
}

impl JointKind {
    /// The faces on both sides; none for the ground.
    pub fn sides(&self) -> [&[BodyFace]; 2] {
        match self {
            JointKind::Faces { first, second, .. } => [first, second],
            JointKind::Bolt(Bolt { ends, .. }) | JointKind::Spring(Spring { ends, .. }) => {
                [&ends[0], &ends[1]]
            }
            JointKind::Weld(Weld { ends, .. })
            | JointKind::Connector(Connector { ends, .. })
            | JointKind::Strut(Strut { ends, .. }) => [&ends[0], &ends[1]],
        }
    }
}

/// What two touching faces can do to each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FaceJoint {
    /// They move as one.
    Bonded,
    /// They slide, but never part. Linear.
    Sliding,
    /// They slide without friction and may part.
    Touching,
    /// They may part; while they touch they slide only when pushed along
    /// harder than this many times the pressure.
    Friction(f64),
    /// The same, and the friction is no more than the second value, MPa, however
    /// hard they are pressed.
    FrictionUpTo(f64, f64),
    /// They may part; while they touch they do not slide.
    Rough,
    /// A layer of glue holds them until it lets go; then they may part.
    Glued(Glue),
}

impl FaceJoint {
    /// Does it need steps, because what touches is not known beforehand?
    pub fn opens(self) -> bool {
        !matches!(self, FaceJoint::Bonded | FaceJoint::Sliding)
    }
}

/// Where the faces stand before any load.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum StartGap {
    /// They just touch, whatever small gap or overlap the shapes have.
    #[default]
    Closed,
    /// As the shapes are: a gap has to close, an overlap presses.
    AsDrawn,
    /// This gap everywhere, mm; below zero a press fit.
    Set(f64),
}

/// A bolt that stands for its solid: a beam between two groups of faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Bolt {
    /// Under the head, and under the nut or in the threaded hole.
    pub ends: [Vec<BodyFace>; 2],
    /// Where the beam starts and ends.
    pub axis: [DVec3; 2],
    pub diameter: f64,
    /// How far from the axis the head and the nut press on their faces, mm;
    /// 0 stands for the usual 0.8 times the diameter. In a threaded hole the
    /// bolt holds by the thread near its end instead.
    pub bearing: [f64; 2],
    pub material: Material,
    /// The tension after tightening, N.
    pub preload: Option<f64>,
}

/// A spring between the middles of two groups of faces; an empty second
/// group is the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Spring {
    pub ends: [Vec<BodyFace>; 2],
    /// Along X, Y and Z, N/mm.
    pub stiffness: DVec3,
    /// About X, Y and Z, N·mm/rad.
    pub turning: DVec3,
}
