// SPDX-License-Identifier: AGPL-3.0-or-later
//! What comes out. Design: `docs/design/impact.md`.

use crate::vec3::V3;
use crate::{Energies, Through};
use kangal_fe::nonlinear::point::PointFault;
use kangal_fe::nonlinear::RoomState;

/// A largest value and where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Peak {
    pub value: f64,
    pub body: usize,
    pub element: usize,
    /// In the undeformed part.
    pub at: V3,
}

/// The state at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryPoint {
    /// s.
    pub time: f64,
    pub energies: Energies,
    /// Mass times speed, of all bodies together.
    pub momentum: V3,
    /// The force of each floor on the bodies, mean since the last point.
    pub floors: Vec<V3>,
    /// The force of what holds the bodies, likewise.
    pub held: V3,
    /// The speed of the centre of mass of each body.
    pub speed: Vec<V3>,
    /// The energy plastic flow took in each body; `energies` has their sum.
    pub plastic: Vec<f64>,
    /// The largest equivalent stress now.
    pub stress: Peak,
    /// The part of the elements that broke.
    pub broken: f64,
    /// Displacement and velocity of each watched node.
    pub watched: Vec<[V3; 2]>,
    /// Pressure and volume of each closed room.
    pub rooms: Vec<RoomState>,
}

/// The largest equivalent stress of an element over the time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MostStress {
    pub value: f64,
    /// When, s.
    pub time: f64,
}

/// The fields of one body.
#[derive(Clone, Debug, PartialEq)]
pub struct Fields {
    /// Three values per node.
    pub displacement: Vec<f64>,
    pub velocity: Vec<f64>,
    /// The true stress at each node, `xx yy zz yz xz xy`, mean of the whole
    /// elements there.
    pub stress: Vec<[f64; 6]>,
    /// The equivalent plastic strain likewise.
    pub plastic_strain: Vec<f64>,
    /// For each element whether it is whole. Of a wall the elements are its
    /// triangles, its stress is that of the more strained side.
    pub whole: Vec<bool>,
    /// Of a bar: how each of its points has turned, as an axis with the angle for its
    /// length. Empty for others.
    pub turned: Vec<V3>,
}

/// A kept state.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// s.
    pub time: f64,
    pub bodies: Vec<Fields>,
}

/// What a link carried when it carried most.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LinkMost {
    /// Along its first axis or its line; above zero it pulls.
    pub along: f64,
    pub across: f64,
    /// When, s.
    pub time: f64,
    /// The largest moment, at whatever time.
    pub twist: f64,
    /// The part of the given stiffness that the steps allowed, usually 1.
    pub left: f64,
    /// Force and moment on its first end along its axes, and how the second
    /// end had moved against it: when it carried most, or, in one of
    /// [`crate::Study::rows`], when all of the row did.
    pub force: [f64; 6],
    pub motion: [f64; 6],
    /// When it began to let go, s.
    pub broke_at: Option<f64>,
}

/// What became of a layer of glue.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayerMost {
    /// The area that holds in the end, and the one that let go.
    pub holds: f64,
    pub gone: f64,
    /// The largest part of its strength that was used at any time; 1 where it
    /// gave way.
    pub used: f64,
    /// The largest force on the first body, and when, s.
    pub force: V3,
    pub time: f64,
    /// When it first gave way, s.
    pub torn_at: Option<f64>,
    /// As of a link.
    pub left: f64,
}

/// What became of a closed room.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoomMost {
    /// The highest and the lowest absolute pressure, and when, s.
    pub highest: [f64; 2],
    pub lowest: [f64; 2],
    /// The part of its gas that left through the hole.
    pub lost: f64,
    /// When an element of its skin broke, s: from then on it stands under the
    /// pressure outside.
    pub torn: Option<f64>,
}

/// How a study ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ending {
    /// At its time.
    Complete,
    /// The bodies left the floor.
    Left,
    Stopped,
    /// An element was pressed to nothing: take smaller elements, or let the
    /// material break.
    Crushed(Peak),
    /// The numbers grew without bound.
    Unstable,
    /// An element of a body that does not break was strained beyond `last`, the end
    /// of a curve that says nothing of what follows. The value is its plastic strain.
    BeyondCurve {
        at: Peak,
        last: f64,
    },
    /// The law of a body gave no answer in an element.
    NoAnswer {
        at: Peak,
        fault: PointFault,
    },
}

impl Ending {
    /// Did the numbers break down? Then nothing at the end is to be used: not
    /// where the bodies are, nor how fast, nor what is left of them.
    pub fn broke_down(&self) -> bool {
        matches!(self, Ending::Crushed(_) | Ending::Unstable)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub ending: Ending,
    /// By rising time; the first is the start.
    pub history: Vec<HistoryPoint>,
    pub frames: Vec<Frame>,
    /// For each body and element the largest stress over all steps.
    pub most: Vec<Vec<MostStress>>,
    /// The largest of them, and when.
    pub largest: (Peak, f64),
    pub steps: usize,
    /// The shortest and the longest step, s.
    pub step: [f64; 2],
    /// Elements taken out because they allowed too short a step.
    pub short: usize,
    /// The mass each body got for longer steps, as a part of its own. As in all lists
    /// by body the walls come after the solids, and the bars after them.
    pub added: Vec<f64>,
    /// How far bodies went into each other or a floor, as a part of a facet.
    pub depth: f64,
    /// How many nodes follow for each bond.
    pub bonded: Vec<usize>,
    pub links: Vec<LinkMost>,
    pub layers: Vec<LayerMost>,
    pub rooms: Vec<RoomMost>,
    /// The largest shear of a body that flowed by a law of its own
    /// ([`kangal_fe::nonlinear::sheared`]).
    pub sheared: f64,
    /// Bodies found in themselves or in each other at a kept state.
    pub through: Vec<Through>,
}

impl Outcome {
    /// The largest stress over the time at every node of body `b`, `nodes` of
    /// them with `elements` around: the mean of the largest values of the
    /// elements there, which need not come at the same time.
    pub fn most_at_nodes<'e>(
        &self,
        b: usize,
        nodes: usize,
        elements: impl Iterator<Item = &'e [u32]>,
    ) -> Vec<f64> {
        let mut sum = vec![[0.0f64; 2]; nodes];
        for (own, most) in elements.zip(&self.most[b]) {
            for &n in own {
                sum[n as usize][0] += most.value;
                sum[n as usize][1] += 1.0;
            }
        }
        sum.iter().map(|s| s[0] / s[1].max(1.0)).collect()
    }
}
